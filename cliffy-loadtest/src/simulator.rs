// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! User simulation for scale testing
//!
//! Simulates concurrent users generating observations and syncing state.
//!
//! ## What this simulator is (post WS-L salvage, 2026-10)
//!
//! An [`ObservationSet`] client. Each replica holds the salvaged CRDT —
//! a G-Set whose merge is union, a true join-semilattice — and "converged"
//! means exactly what the Phase 1 probes mean by it: **every replica holds
//! the union of all emitted observations**, with bit-identical projections.
//! The network layer ([`crate::network`]) is doctrine-free plumbing and is
//! unchanged.
//!
//! ## What it was, and why it changed
//!
//! Until WS-L the simulator merged raw GA3 values with `(a + b) / 2` under
//! the doc comment "CRDT merge via geometric mean" — the exact
//! non-semilattice doctrine the 2026-08-26 salvage executed, *reimplemented
//! inline* in a crate that never imported the deleted API and so was
//! invisible to the reference-based deletion audit (RABBIT_HOLE_2026-10-16:
//! the third resurrection axis). Its convergence test asserted a loop
//! counter; its CI scale lines selected zero tests. Those are fixed here
//! by value oracle: the in-crate `tests` module and `tests/convergence.rs` assert
//! the union, never agreement with an arbitrary reference.

use crate::metrics::{ConvergenceMetrics, Stopwatch, ThroughputMetrics};
use crate::network::{LatencyModel, NetworkTopology};
use cliffy_protocols::observation::{
    Observation, ObservationKey, ObservationSet, VectorObservation,
};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;
use uuid::Uuid;

/// User behavior patterns
#[derive(Debug, Clone)]
pub enum UserBehavior {
    /// Random operations at fixed rate
    Random {
        /// Operations per second
        ops_per_second: f64,
    },

    /// Realistic typing pattern with bursts
    Typing {
        /// Words per minute
        wpm: f64,
        /// Burst factor (1.0 = no bursts, 2.0 = double speed bursts)
        burst_factor: f64,
    },

    /// Drawing strokes (whiteboard simulation)
    Drawing {
        /// Strokes per minute
        strokes_per_minute: f64,
        /// Points per stroke
        points_per_stroke: usize,
    },

    /// Idle with occasional bursts
    Bursty {
        /// Ratio of time spent idle (0-1)
        idle_ratio: f64,
        /// Number of operations per burst
        burst_size: usize,
    },
}

impl Default for UserBehavior {
    fn default() -> Self {
        Self::Random {
            ops_per_second: 1.0,
        }
    }
}

impl UserBehavior {
    /// Get operations per second for this behavior
    #[must_use]
    pub fn ops_per_second(&self) -> f64 {
        match self {
            Self::Random { ops_per_second } => *ops_per_second,
            Self::Typing { wpm, .. } => wpm * 5.0 / 60.0, // ~5 chars per word
            Self::Drawing {
                strokes_per_minute,
                points_per_stroke,
            } => strokes_per_minute / 60.0 * *points_per_stroke as f64,
            Self::Bursty {
                idle_ratio,
                burst_size,
            } => {
                let active_ratio = 1.0 - idle_ratio;
                *burst_size as f64 * active_ratio
            }
        }
    }
}

/// A simulated user: one replica of the shared [`ObservationSet`].
///
/// The user emits observations (never mutates a shared value) and merges
/// peers' sets by union. Emission is local; merge is the CRDT.
#[derive(Debug)]
pub struct SimulatedUser {
    /// Unique user ID — the `participant_id` of every observation it emits
    pub id: Uuid,
    /// This replica's state: the salvaged CRDT
    pub state: ObservationSet,
    /// User behavior pattern
    pub behavior: UserBehavior,
    /// Observations generated (== the user's next `seq`)
    pub operation_count: usize,
    /// Bumped whenever this replica's set gains an entry. Gossip uses it to
    /// skip pairs that have nothing to say to each other: a peer only
    /// ships a delta when its version is newer than the one the receiver
    /// last saw from it. Steady state is O(n²) integer compares, not
    /// O(n² · |set|) scans.
    pub version: u64,
    /// Per-peer version this replica last synced FROM (`peer -> version`).
    /// A peer at or below that version has nothing new for us.
    pub last_synced_from: HashMap<usize, u64>,
}

impl SimulatedUser {
    /// Create a new simulated user
    #[must_use]
    pub fn new(behavior: UserBehavior) -> Self {
        Self::with_id(Uuid::new_v4(), behavior)
    }

    /// Create a simulated user with a fixed participant id (tests, replays)
    #[must_use]
    pub fn with_id(id: Uuid, behavior: UserBehavior) -> Self {
        Self {
            id,
            state: ObservationSet::new(),
            behavior,
            operation_count: 0,
            version: 0,
            last_synced_from: HashMap::new(),
        }
    }

    /// Emit one observation into this replica.
    ///
    /// Alternates scalar and vector payloads so both projections are
    /// exercised. Values come from the thread-local RNG: a loadtest cares
    /// about convergence and throughput under *some* traffic, not replay.
    pub fn generate_operation(&mut self) {
        let seq = self.operation_count as u64;
        let unit = || rand::random::<f64>() * 2.0 - 1.0;
        let obs = if seq.is_multiple_of(2) {
            Observation::new_scalar(self.id, seq, unit())
        } else {
            Observation::new_vector(
                self.id,
                seq,
                VectorObservation {
                    x: unit(),
                    y: unit(),
                    z: unit(),
                },
            )
        };
        self.state.insert(obs);
        self.operation_count += 1;
        self.version += 1;
    }

    /// Merge a peer's replica: union. This is the entire CRDT.
    ///
    /// Returns whether anything was absorbed (false = idempotent no-op).
    pub fn merge(&mut self, other: &ObservationSet) -> bool {
        let changed = self.state.merge(other);
        if changed {
            self.version += 1;
        }
        changed
    }

    /// Receive an anti-entropy delta from `peer` (who is at `peer_version`).
    /// Returns the number of entries absorbed.
    pub fn receive_delta(
        &mut self,
        peer: usize,
        peer_version: u64,
        delta: &[Observation],
    ) -> usize {
        let before = self.state.len();
        self.state.merge_delta(delta);
        let absorbed = self.state.len() - before;
        if absorbed > 0 {
            self.version += 1;
        }
        self.last_synced_from.insert(peer, peer_version);
        absorbed
    }

    /// Whether `peer` (currently at `peer_version`) owes us a delta.
    #[must_use]
    pub fn needs_delta_from(&self, peer: usize, peer_version: u64) -> bool {
        self.last_synced_from
            .get(&peer)
            .is_none_or(|&v| peer_version > v)
    }

    /// Keys this replica is missing relative to `other`.
    #[must_use]
    pub fn missing_from(&self, other: &ObservationSet) -> BTreeSet<ObservationKey> {
        let mine: BTreeSet<ObservationKey> = self.state.iter().map(Observation::key).collect();
        other
            .iter()
            .map(Observation::key)
            .filter(|k| !mine.contains(k))
            .collect()
    }
}

/// Result of a simulation run
#[derive(Debug)]
pub struct SimulationResult {
    /// Whether every replica holds the union of all emitted observations
    /// (the value oracle — NOT "distance to user 0 is small")
    pub converged: bool,
    /// Time to convergence (if achieved)
    pub convergence_time: Option<Duration>,
    /// Total simulation duration
    pub total_duration: Duration,
    /// Convergence metrics
    pub convergence_metrics: ConvergenceMetrics,
    /// Throughput metrics
    pub throughput_metrics: ThroughputMetrics,
    /// Number of users simulated
    pub user_count: usize,
    /// Final replica states (the salvaged CRDT, one per user). MOVED out of
    /// the simulation by `finish()` — never cloned — so a 10k-replica run
    /// holds one copy of each set, not two.
    pub final_states: Vec<ObservationSet>,
    /// Every observation emitted during the run — the ground truth the
    /// convergence oracle is stated against (one copy, key-ordered).
    pub emitted_observations: Vec<Observation>,
}

impl SimulationResult {
    /// The value oracle as a method: the number of replicas that do NOT
    /// hold exactly the emitted union. Zero ⟺ converged by the oracle.
    #[must_use]
    pub fn replicas_missing_any(&self) -> usize {
        let union: BTreeSet<ObservationKey> = self
            .emitted_observations
            .iter()
            .map(Observation::key)
            .collect();
        self.final_states
            .iter()
            .filter(|r| {
                let held: BTreeSet<ObservationKey> = r.iter().map(Observation::key).collect();
                held != union
            })
            .count()
    }

    /// Check a per-replica invariant on the END STATE via `cliffy-test`.
    ///
    /// `check` runs once per replica and returns `Pass` when the replica is
    /// acceptable, or `Fail` with its distance from the expected manifold.
    /// The report is `cliffy-test`'s own, so scale runs and unit tests share
    /// one verdict vocabulary. This is the `cliffy-test` integration the
    /// crate declared and never had (WS-L).
    ///
    /// # Panics
    ///
    /// Never: the cursor is a private `Mutex` with no contention path that
    /// can poison it, and the replica index is taken modulo a non-zero
    /// length.
    pub fn verify_replicas(
        &self,
        name: &str,
        check: impl Fn(&ObservationSet) -> cliffy_test::result::TestResult + Send + Sync + 'static,
    ) -> cliffy_test::result::InvariantTestReport {
        use cliffy_test::invariants::{ImpossibleInvariant, Invariant as _};
        use std::sync::{Arc, Mutex};

        let replicas: Arc<[ObservationSet]> = Arc::from(&self.final_states[..]);
        let cursor = Arc::new(Mutex::new(0usize));
        let n = replicas.len().max(1);
        let invariant = ImpossibleInvariant::new(name, move || {
            // A private, never-poisoned lock: unwrap_or_else on the poisoned
            // guard recovers the counter rather than panicking.
            let idx = {
                let mut c = cursor
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let i = *c;
                *c += 1;
                i
            };
            let Some(replica) = replicas.get(idx % n) else {
                return cliffy_test::result::TestResult::Fail(
                    cliffy_test::error::GeometricError::new(1.0, "no replicas"),
                );
            };
            check(replica)
        });
        invariant.verify(n)
    }
}

/// Main simulation runner
pub struct Simulation {
    users: Vec<SimulatedUser>,
    topology: NetworkTopology,
    latency_model: LatencyModel,
    /// Fraction of the union a replica may be missing and still count as
    /// converged. The default (0.0) is exact: every replica holds all.
    convergence_threshold: f64,
    /// Ground-truth log of every observation emitted (keyed, ordered)
    emitted: BTreeMap<ObservationKey, Observation>,
}

impl Simulation {
    /// Create a new simulation with the specified number of users
    #[must_use]
    pub fn new(user_count: usize, behavior: &UserBehavior) -> Self {
        let users = (0..user_count)
            .map(|_| SimulatedUser::new(behavior.clone()))
            .collect();

        Self {
            users,
            topology: NetworkTopology::default(),
            latency_model: LatencyModel::default(),
            convergence_threshold: crate::DEFAULT_CONVERGENCE_THRESHOLD,
            emitted: BTreeMap::new(),
        }
    }

    /// Read-only view of every replica's set (the value oracle's subject)
    #[must_use]
    pub fn replica_sets(&self) -> Vec<ObservationSet> {
        self.users.iter().map(|u| u.state.clone()).collect()
    }

    /// Every observation emitted so far
    #[must_use]
    pub fn emitted_observations(&self) -> Vec<Observation> {
        self.emitted.values().cloned().collect()
    }

    /// Set the network topology
    #[must_use]
    pub const fn with_topology(mut self, topology: NetworkTopology) -> Self {
        self.topology = topology;
        self
    }

    /// Set the latency model
    #[must_use]
    pub const fn with_latency(mut self, latency: LatencyModel) -> Self {
        self.latency_model = latency;
        self
    }

    /// Set the convergence threshold: the fraction of the union a replica
    /// may be missing (0.0 = exact). Values are clamped to [0, 1].
    #[must_use]
    pub fn with_threshold(mut self, threshold: f64) -> Self {
        self.convergence_threshold = threshold.clamp(0.0, 1.0);
        self
    }

    /// Run simulation for a fixed duration
    pub fn run(&mut self, duration: Duration) -> SimulationResult {
        let stopwatch = Stopwatch::start();
        let mut convergence_metrics = ConvergenceMetrics::new();
        let mut throughput_metrics = ThroughputMetrics::new();

        let ops_per_user = self.users.first().map_or(0.0, |u| {
            u.behavior.ops_per_second() * duration.as_secs_f64()
        }) as usize;

        // Emit operations in parallel using Rayon (each user into its own
        // replica; the emission log is folded back sequentially afterwards)
        let before: Vec<usize> = self.users.iter().map(|u| u.operation_count).collect();
        self.users.par_iter_mut().for_each(|user| {
            for _ in 0..ops_per_user {
                user.generate_operation();
            }
        });
        self.record_new_emissions(&before);

        // Simulate sync rounds
        let sync_rounds = 10;
        for _ in 0..sync_rounds {
            self.sync_round(&mut throughput_metrics);
        }

        let total_duration = stopwatch.elapsed();
        throughput_metrics.total_operations = self.users.iter().map(|u| u.operation_count).sum();
        throughput_metrics.finalize(total_duration);

        let (converged, missing_fraction) = self.check_convergence();
        convergence_metrics.record_divergence(missing_fraction);
        if converged {
            convergence_metrics.mark_converged(total_duration);
        }

        self.finish(
            &stopwatch,
            convergence_metrics,
            throughput_metrics,
            converged,
        )
    }

    /// Assemble the result, MOVING replica sets out of `users` (each user
    /// is left with an empty set — a run consumes the simulation's state).
    /// One copy of every set, one copy of the emission log, nothing cloned.
    fn finish(
        &mut self,
        stopwatch: &Stopwatch,
        mut convergence_metrics: ConvergenceMetrics,
        mut throughput_metrics: ThroughputMetrics,
        converged: bool,
    ) -> SimulationResult {
        let total_duration = stopwatch.elapsed();
        throughput_metrics.total_operations = self.users.iter().map(|u| u.operation_count).sum();
        throughput_metrics.finalize(total_duration);
        if converged {
            convergence_metrics.mark_converged(total_duration);
        }
        let final_states: Vec<ObservationSet> = self
            .users
            .iter_mut()
            .map(|u| std::mem::take(&mut u.state))
            .collect();
        let emitted_observations = self.emitted.values().cloned().collect();
        SimulationResult {
            converged,
            convergence_time: converged.then_some(total_duration),
            total_duration,
            convergence_metrics,
            throughput_metrics,
            user_count: final_states.len(),
            final_states,
            emitted_observations,
        }
    }

    /// Fold each user's newly-emitted observations into the ground-truth
    /// log (every observation a user emitted is in that user's own set).
    fn record_new_emissions(&mut self, before: &[usize]) {
        for (user, &start) in self.users.iter().zip(before) {
            for obs in user.state.iter() {
                if obs.seq >= start as u64 {
                    self.emitted.insert(obs.key(), obs.clone());
                }
            }
        }
    }

    /// The convergence oracle.
    ///
    /// Returns `(converged, missing_fraction)` where `missing_fraction` is
    /// the largest fraction of the emitted union that ANY replica lacks.
    /// `converged` is `missing_fraction <= threshold`. With no emissions
    /// the run is trivially converged.
    fn check_convergence(&self) -> (bool, f64) {
        let union_len = self.emitted.len();
        if union_len == 0 {
            return (true, 0.0);
        }
        let worst = self
            .users
            .iter()
            .map(|u| {
                let held = u
                    .state
                    .iter()
                    .filter(|o| self.emitted.contains_key(&o.key()))
                    .count();
                1.0 - (held as f64 / union_len as f64)
            })
            .fold(0.0, f64::max);
        (worst <= self.convergence_threshold, worst)
    }

    /// Emit `ops_per_user` observations per user up front, then sync until
    /// every replica holds the union — or until `timeout`.
    ///
    /// This is the shape a collaborative session actually has (a burst of
    /// edits, then convergence), and unlike [`Simulation::run_until_convergence`] it
    /// TERMINATES: the target is fixed once the budget is spent, so a lost
    /// message is repaired by a later round rather than chased forever.
    pub fn run_until_converged(
        &mut self,
        timeout: Duration,
        ops_per_user: usize,
    ) -> SimulationResult {
        let stopwatch = Stopwatch::start();
        let mut convergence_metrics = ConvergenceMetrics::new();
        let mut throughput_metrics = ThroughputMetrics::new();

        // Emit the budget (parallel; each user into its own replica).
        let before: Vec<usize> = self.users.iter().map(|u| u.operation_count).collect();
        self.users.par_iter_mut().for_each(|user| {
            for _ in 0..ops_per_user {
                user.generate_operation();
            }
        });
        self.record_new_emissions(&before);

        // Sync to quiescence.
        let mut converged = false;
        let mut rounds = 0usize;
        while stopwatch.elapsed() < timeout && !converged {
            self.sync_round(&mut throughput_metrics);
            rounds += 1;
            let (ok, missing) = self.check_convergence();
            convergence_metrics.record_divergence(missing);
            converged = ok;
        }

        let total_duration = stopwatch.elapsed();
        throughput_metrics.total_operations = self.users.iter().map(|u| u.operation_count).sum();
        throughput_metrics.finalize(total_duration);
        convergence_metrics.sync_rounds = rounds;
        if converged {
            convergence_metrics.mark_converged(total_duration);
        }

        self.finish(
            &stopwatch,
            convergence_metrics,
            throughput_metrics,
            converged,
        )
    }

    /// Run simulation until convergence or timeout, emitting new
    /// observations on every iteration.
    ///
    /// NOTE: under any packet loss this loop chases a moving target and may
    /// never converge; prefer [`Simulation::run_until_converged`] for scenarios.
    pub fn run_until_convergence(&mut self, timeout: Duration) -> SimulationResult {
        let stopwatch = Stopwatch::start();
        let mut convergence_metrics = ConvergenceMetrics::new();
        let mut throughput_metrics = ThroughputMetrics::new();

        let check_interval = Duration::from_millis(100);
        let mut converged = false;

        while stopwatch.elapsed() < timeout && !converged {
            // Generate some operations
            let before: Vec<usize> = self.users.iter().map(|u| u.operation_count).collect();
            self.users.par_iter_mut().for_each(|user| {
                user.generate_operation();
            });
            self.record_new_emissions(&before);

            // Sync
            self.sync_round(&mut throughput_metrics);

            // Check convergence against the union oracle
            let (ok, missing) = self.check_convergence();
            convergence_metrics.record_divergence(missing);
            converged = ok;

            if !converged {
                std::thread::sleep(check_interval);
            }
        }

        let total_duration = stopwatch.elapsed();
        throughput_metrics.total_operations = self.users.iter().map(|u| u.operation_count).sum();
        throughput_metrics.finalize(total_duration);

        if converged {
            convergence_metrics.mark_converged(total_duration);
        }

        self.finish(
            &stopwatch,
            convergence_metrics,
            throughput_metrics,
            converged,
        )
    }

    /// Perform one round of state synchronization.
    ///
    /// Gossip ships DELTAS, not states: a peer sends only the entries the
    /// receiver lacks (`ObservationSet::delta_from`), so an up-to-date pair
    /// exchanges nothing and the round costs O(n² · keys) lookups rather
    /// than O(n³) clones. (Pre-WS-L this cloned every replica's full set
    /// and merged it into every peer — cubic, which is why `scale_1000`
    /// never finished: ~19 s per round at 500 users.)
    ///
    /// The cost this does pay: the round snapshot below is a DEEP CLONE of
    /// every replica's set — O(total state) time and up to 2× resident
    /// memory per round, even at steady state. That is the price of
    /// synchronous-round semantics here; the lookups the version gate
    /// saves are on top of it, not instead of it.
    fn sync_round(&mut self, metrics: &mut ThroughputMetrics) {
        let user_count = self.users.len();

        // One shared snapshot per round: peers read the state as of the
        // round's start (the standard synchronous-gossip semantics). Each
        // set is cloned exactly once per round — not once per peer. See
        // the cost note on this method.
        let snapshot: Vec<std::sync::Arc<ObservationSet>> = self
            .users
            .iter()
            .map(|u| std::sync::Arc::new(u.state.clone()))
            .collect();
        let versions: Vec<u64> = self.users.iter().map(|u| u.version).collect();

        for (i, user) in self.users.iter_mut().enumerate() {
            let peers = self.topology.get_peers(i, user_count);
            for peer_idx in peers {
                let (Some(peer_state), Some(&peer_version)) =
                    (snapshot.get(peer_idx), versions.get(peer_idx))
                else {
                    continue;
                };
                // Version gate: a peer we are already caught up with owes
                // us nothing — skip the scan entirely.
                if !user.needs_delta_from(peer_idx, peer_version) {
                    continue;
                }
                let dropped = self.latency_model.should_drop();
                metrics.record_message(dropped);
                if dropped {
                    continue; // last_synced_from is NOT advanced: retry next round
                }
                let delta = peer_state.delta_from(&user.state);
                let absorbed = user.receive_delta(peer_idx, peer_version, &delta);
                if absorbed > 0 {
                    metrics.record_bytes(absorbed);
                }
            }
        }
    }

    /// Get user count
    #[must_use]
    pub const fn user_count(&self) -> usize {
        self.users.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{LatencyModel, NetworkTopology};
    use cliffy_protocols::projection::scalar_mean;
    use std::collections::BTreeMap;

    fn full_mesh(users: usize, ops: f64) -> Simulation {
        Simulation::new(
            users,
            &UserBehavior::Random {
                ops_per_second: ops,
            },
        )
        .with_topology(NetworkTopology::FullMesh)
        .with_latency(LatencyModel::local())
    }

    fn index<'a>(
        obs: impl Iterator<Item = &'a Observation>,
    ) -> BTreeMap<ObservationKey, Observation> {
        obs.map(|o| (o.key(), o.clone())).collect()
    }

    #[test]
    fn test_simulated_user() {
        let mut user = SimulatedUser::new(UserBehavior::Random {
            ops_per_second: 10.0,
        });
        assert_eq!(user.operation_count, 0);
        user.generate_operation();
        assert_eq!(user.operation_count, 1);
        assert_eq!(user.state.len(), 1, "emission lands in the replica");
    }

    #[test]
    fn emissions_are_keyed_and_do_not_collide() {
        let mut a = SimulatedUser::new(UserBehavior::default());
        let mut b = SimulatedUser::new(UserBehavior::default());
        for _ in 0..5 {
            a.generate_operation();
            b.generate_operation();
        }
        assert_eq!(a.state.len(), 5);
        assert_eq!(b.state.len(), 5);
        assert!(a.state.iter().all(|o| o.participant_id == a.id));
        assert!(b.state.iter().all(|o| o.participant_id == b.id));
    }

    #[test]
    fn merge_is_union_and_idempotent() {
        let mut a = SimulatedUser::new(UserBehavior::default());
        let mut b = SimulatedUser::new(UserBehavior::default());
        a.generate_operation();
        b.generate_operation();
        b.generate_operation();
        assert!(a.merge(&b.state), "absorbs b's two observations");
        assert_eq!(a.state.len(), 3);
        assert!(!a.merge(&b.state), "re-merge is a no-op");
        assert_eq!(a.missing_from(&b.state).len(), 0);
    }

    #[test]
    fn test_simulation_basic() {
        let behavior = UserBehavior::Random {
            ops_per_second: 10.0,
        };
        let mut sim = Simulation::new(10, &behavior);
        let result = sim.run(Duration::from_millis(100));

        assert_eq!(result.user_count, 10);
        assert!(result.throughput_metrics.total_operations > 0);
        assert_eq!(
            result.emitted_observations.len(),
            result.throughput_metrics.total_operations,
            "emission log == operations counted"
        );
    }

    /// The value oracle, not a loop counter: full mesh + no loss + enough
    /// rounds ⟹ every replica holds exactly the union, and the projection
    /// is bit-identical on every replica. (Before WS-L this test asserted
    /// `check_count > 0` — the fourth vacuous-success predicate in the repo.)
    #[test]
    fn test_simulation_convergence() {
        let behavior = UserBehavior::Random {
            ops_per_second: 1.0,
        };
        let mut sim = Simulation::new(5, &behavior)
            .with_topology(NetworkTopology::FullMesh)
            .with_latency(LatencyModel::local());

        let result = sim.run_until_convergence(Duration::from_secs(2));

        assert!(result.converged, "must converge by the union oracle");
        let union = index(result.emitted_observations.iter());
        assert!(!union.is_empty());
        for (i, r) in result.final_states.iter().enumerate() {
            assert_eq!(index(r.iter()), union, "replica {i}");
        }
        let means: Vec<_> = result
            .final_states
            .iter()
            .map(|r| scalar_mean(r).map(f64::to_bits))
            .collect();
        assert!(
            means.windows(2).all(|w| w[0] == w[1]),
            "bit-identical means"
        );
        // Exactly zero missing — a bit identity, not a tolerance.
        assert_eq!(
            result.convergence_metrics.max_divergence.to_bits(),
            0.0f64.to_bits(),
            "missing fraction, not a distance"
        );
    }

    #[test]
    fn convergence_flag_equals_the_value_oracle_under_loss() {
        // 30% loss, few rounds: whatever happens, the flag must agree.
        let mut sim = Simulation::new(
            16,
            &UserBehavior::Random {
                ops_per_second: 2.0,
            },
        )
        .with_topology(NetworkTopology::FullMesh)
        .with_latency(LatencyModel::custom(20.0, 2.0, 0.3, 0.0));
        let result = sim.run(Duration::from_millis(20));
        let union = index(result.emitted_observations.iter());
        let all = result.final_states.iter().all(|r| index(r.iter()) == union);
        assert_eq!(result.converged, all);
    }

    /// The declared `cliffy-test` integration, made real: an invariant
    /// over the END STATE of every replica, in cliffy-test's own vocabulary.
    #[test]
    fn cliffy_test_invariant_runs_over_every_replica() {
        use cliffy_test::result::TestResult;
        let mut sim = full_mesh(6, 40.0);
        let result = sim.run(Duration::from_millis(100));
        let report = result.verify_replicas("every replica holds >= 1 observation", |r| {
            if r.is_empty() {
                TestResult::Fail(cliffy_test::error::GeometricError::new(
                    1.0,
                    "replica is empty",
                ))
            } else {
                TestResult::Pass
            }
        });
        assert_eq!(report.samples, 6, "one sample per replica");
        assert!(
            report.verified,
            "all replicas pass: {:?}",
            report.sample_errors
        );
        assert_eq!(report.failures, 0);

        // And a failing invariant is reported as failing — never vacuous.
        let failing = result.verify_replicas("impossible: replica is empty", |r| {
            if r.is_empty() {
                TestResult::Pass
            } else {
                TestResult::Fail(cliffy_test::error::GeometricError::new(1.0, "not empty"))
            }
        });
        assert_eq!(failing.failures, 6);
        assert!(!failing.verified);
    }

    #[test]
    fn empty_run_is_trivially_converged() {
        let mut sim = Simulation::new(
            4,
            &UserBehavior::Random {
                ops_per_second: 0.0,
            },
        );
        let result = sim.run(Duration::from_millis(10));
        assert!(result.converged);
        assert!(
            result.emitted_observations.is_empty(),
            "no ops → no emissions"
        );
    }
}
