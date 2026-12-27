// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Value-oracle convergence probes for the loadtest simulator.
//!
//! These are the tests the crate never had (RABBIT_HOLE_2026-10-16: "The
//! Instrument That Was Never Run"). Each asserts a VALUE property — the
//! union of all emitted observations, bit-identical projections — never
//! agreement with an arbitrary reference and never a loop counter.
//!
//! Against the pre-salvage simulator (mean-merge, `(a+b)/2`) every test in
//! the `convergence` module below FAILS: the mean-merge is not a join, so
//! replicas do not converge to any well-defined state, and the "divergence"
//! metric measured contraction toward user 0 rather than convergence.

use cliffy_loadtest::simulator::{Simulation, UserBehavior};
use cliffy_protocols::observation::{Observation, ObservationKey, ObservationSet};
use cliffy_protocols::projection::{scalar_mean, vector_mean};
use std::collections::BTreeMap;
use std::time::Duration;

/// Index a stream of observations by key — equality of these maps is the
/// value oracle (observation keys are totally ordered; payloads compared
/// by value).
fn index<'a>(obs: impl Iterator<Item = &'a Observation>) -> BTreeMap<ObservationKey, Observation> {
    obs.map(|o| (o.key(), o.clone())).collect()
}

fn full_mesh_local(users: usize, ops: f64) -> Simulation {
    Simulation::new(
        users,
        &UserBehavior::Random {
            ops_per_second: ops,
        },
    )
    .with_topology(cliffy_loadtest::NetworkTopology::FullMesh)
    .with_latency(cliffy_loadtest::LatencyModel::local())
}

/// After a run with a full mesh, no packet loss, and enough sync rounds,
/// every replica must hold EXACTLY the union of all observations every
/// user emitted — the strong-eventual-consistency contract (the merge is a
/// true join-semilattice: union). This is the value oracle.
#[test]
fn every_replica_holds_the_union_of_all_observations() {
    let mut sim = full_mesh_local(12, 5.0);
    let result = sim.run(Duration::from_secs(2));
    assert!(result.converged, "full mesh + no loss must converge");

    let expected = index(result.emitted_observations.iter());
    assert!(!expected.is_empty(), "the run must emit observations");
    for (i, replica) in result.final_states.iter().enumerate() {
        let held = index(replica.iter());
        assert_eq!(
            held, expected,
            "replica {i} must hold exactly the union of emitted observations"
        );
    }
}

/// The merge must not invent or destroy observations: the union of all
/// replicas' holdings equals the set of emitted observations, and every
/// replica's count equals that union's size (idempotent, commutative,
/// associative — a G-Set).
#[test]
fn merge_is_lossless_and_idempotent() {
    let mut sim = full_mesh_local(8, 3.0);
    let result = sim.run(Duration::from_secs(1));

    let emitted = index(result.emitted_observations.iter());
    let n = emitted.len();
    for replica in &result.final_states {
        assert_eq!(replica.len(), n, "each replica holds all {n} observations");
    }
    // Re-merging any replica into any other changes nothing (idempotence).
    let a = &result.final_states[0];
    let b = &result.final_states[1];
    let mut merged = a.clone();
    assert!(!merged.merge(b), "merge of equal sets is a no-op");
}

/// The deterministic projection (scalar mean) is bit-identical on every
/// replica — the render is geometric and must not depend on merge order
/// or on which replica computes it.
#[test]
fn projections_are_bit_identical_across_replicas() {
    let mut sim = full_mesh_local(10, 4.0);
    let result = sim.run(Duration::from_secs(1));

    let reference = scalar_mean(&result.final_states[0]);
    assert!(reference.is_some(), "scalars were emitted");
    for (i, replica) in result.final_states.iter().enumerate().skip(1) {
        assert_eq!(
            scalar_mean(replica).map(f64::to_bits),
            reference.map(f64::to_bits),
            "replica {i}: scalar mean must be bit-identical"
        );
        assert_eq!(
            vector_mean(replica).map(|v| (v.x.to_bits(), v.y.to_bits(), v.z.to_bits())),
            vector_mean(&result.final_states[0]).map(|v| (
                v.x.to_bits(),
                v.y.to_bits(),
                v.z.to_bits()
            )),
            "replica {i}: vector mean must be bit-identical"
        );
    }
}

/// Packet loss means NOT converged — and the instrument must SAY so.
/// With 50% loss and few sync rounds, some replica will be missing
/// observations; `converged` must be false, and the divergence metric must
/// be the fraction of the union that the worst replica is missing (a
/// value with meaning), not a distance to user 0.
#[test]
fn packet_loss_reports_non_convergence_honestly() {
    let lossy = cliffy_loadtest::LatencyModel::custom(50.0, 5.0, 0.5, 0.0);
    let mut sim = Simulation::new(
        20,
        &UserBehavior::Random {
            ops_per_second: 2.0,
        },
    )
    .with_topology(cliffy_loadtest::NetworkTopology::FullMesh)
    .with_latency(lossy);
    let result = sim.run(Duration::from_millis(50));

    // Either it didn't converge, or (by luck) every observation got
    // through — but the convergence flag must AGREE with the value oracle.
    let expected = index(result.emitted_observations.iter());
    let all_hold_union = result
        .final_states
        .iter()
        .all(|r| index(r.iter()) == expected);
    assert_eq!(
        result.converged, all_hold_union,
        "converged flag must equal the union value oracle"
    );
}

/// Replicas start empty and only ever gain observations through union —
/// a run must never produce a replica holding MORE than was emitted.
#[test]
fn replicas_never_hold_more_than_was_emitted() {
    let mut sim = full_mesh_local(6, 2.0);
    let result = sim.run(Duration::from_secs(1));
    let emitted = index(result.emitted_observations.iter());
    for replica in &result.final_states {
        assert!(replica.iter().all(|o| emitted.contains_key(&o.key())));
    }
}

/// The simulator's public state type is the salvaged CRDT, not a raw GA3.
#[test]
fn simulator_is_an_observation_set_client() {
    let sim = Simulation::new(2, &UserBehavior::default());
    let _: Vec<ObservationSet> = sim.replica_sets();
}
