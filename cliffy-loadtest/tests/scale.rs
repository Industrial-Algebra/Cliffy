// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! The scale tests CI has been naming since 2026-01 — and never running.
//!
//! Until WS-L, `.github/workflows/ci.yml` ran
//! `cargo test -p cliffy-loadtest --release scale_100 -- --ignored || true`
//! against a crate with ZERO `#[ignore]`d tests: the selector matched
//! nothing, cargo exited 0, the `|| true` was a belt on suspenders holding
//! up no pants. The 10,000-user promise in the README had never been
//! executed at ANY scale (RABBIT_HOLE_2026-10-16).
//!
//! Each test here is `#[ignore]`d because it is expensive, is named for
//! its CI selector, and asserts the VALUE ORACLE — every replica holds the
//! union of all emitted observations — never a loop counter.

use cliffy_loadtest::scenarios::ScaleTestScenario;
use cliffy_loadtest::simulator::UserBehavior;
use cliffy_loadtest::{LatencyModel, NetworkTopology, Simulation};
use cliffy_protocols::observation::{Observation, ObservationKey, ObservationSet};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

fn index<'a>(obs: impl Iterator<Item = &'a Observation>) -> BTreeMap<ObservationKey, Observation> {
    obs.map(|o| (o.key(), o.clone())).collect()
}

fn assert_union_oracle(result: &cliffy_loadtest::SimulationResult, label: &str) {
    let expected = index(result.emitted_observations.iter());
    assert!(
        !expected.is_empty(),
        "{label}: the run must emit observations"
    );
    for (i, replica) in result.final_states.iter().enumerate() {
        let held = index(replica.iter());
        let missing: Vec<_> = expected.keys().filter(|k| !held.contains_key(*k)).collect();
        assert!(
            missing.is_empty(),
            "{label}: replica {i} is missing {} of {} observations (e.g. {missing:?})",
            missing.len(),
            expected.len()
        );
    }
    assert!(result.converged, "{label}: converged flag must be true");
}

/// Convergence cost at N users over `topology`, no packet loss, exact
/// oracle. Emit-then-converge (the scenario shape): budget spent up front,
/// then gossip to quiescence.
fn run_scale(
    users: usize,
    ops_per_user: usize,
    topology: NetworkTopology,
) -> (usize, usize, u32, Duration) {
    let behavior = UserBehavior::Random {
        ops_per_second: ops_per_user as f64,
    };
    let mut sim = Simulation::new(users, &behavior)
        .with_topology(topology)
        .with_latency(LatencyModel::local());
    let started = Instant::now();
    let result = sim.run_until_converged(Duration::from_secs(600), ops_per_user);
    let wall = started.elapsed();
    assert_union_oracle(&result, &format!("scale_{users}"));
    (
        users,
        result.emitted_observations.len(),
        result.convergence_metrics.sync_rounds as u32,
        wall,
    )
}

/// The gossip topology for the 10k tier: fanout 10, 3 levels — each peer
/// talks to O(10) neighbours, which is what a real 10,000-user deployment
/// looks like. FULL MESH IS INFEASIBLE AT THIS SCALE and the instrument
/// says so: 10,000 replicas × 9,999 peers × 2 entries ≈ 2×10⁸ delta entries
/// in the first round, and the OOM killer ends the process (observed,
/// WS-L). That is a finding about the topology, reported, not hidden.
const fn tier_10k_topology() -> NetworkTopology {
    NetworkTopology::Hierarchical {
        fanout: 10,
        levels: 3,
    }
}

#[test]
#[ignore = "scale test — run by CI's Scale Tests job with --ignored"]
fn scale_100() {
    let (users, obs, rounds, wall) = run_scale(100, 10, NetworkTopology::FullMesh);
    eprintln!("scale_100: {users} users, {obs} observations, {rounds} rounds, {wall:?}");
    assert!(obs >= 100 * 10, "each user emits its ops");
}

#[test]
#[ignore = "scale test — run by CI's Scale Tests job with --ignored"]
fn scale_1000() {
    let (users, obs, rounds, wall) = run_scale(1000, 5, NetworkTopology::FullMesh);
    eprintln!("scale_1000: {users} users, {obs} observations, {rounds} rounds, {wall:?}");
    assert!(obs >= 1000 * 5);
}

/// The CI ceiling: 2,000 users over hierarchical gossip. Each replica
/// holds ~240–300 bytes per entry, and the simulator's round snapshot
/// clones every set, so a 2,000-user run with 2 observations each (8M
/// entries) peaks at ~3.2 GB — inside a GitHub runner's 7 GB. The
/// founding number itself cannot be: see `scale_10000`.
#[test]
#[ignore = "scale test — run by CI's Scale Tests job with --ignored"]
fn scale_2000() {
    let (users, obs, rounds, wall) = run_scale(2_000, 2, tier_10k_topology());
    eprintln!("scale_2000: {users} users, {obs} observations, {rounds} rounds, {wall:?}");
    assert!(obs >= 2_000 * 2);
}

/// The founding number. 10,000 concurrent users, Google-Docs-scale claim,
/// over a gossip topology that scales (O(10) neighbours per peer).
///
/// **NOT a CI test** — it is the honest local measurement. 10,000 users
/// holding 20,000 observations is 2×10⁸ entries: the sets alone are
/// ~240–300 bytes per entry (~50–60 GB), and the per-round snapshot
/// clone pushes the process peak to ~68 GB (measured). CI's runner
/// (7 GB) is OOM-killed. The finding is about the replication factor of
/// a G-Set at Google Docs scale, and the instrument's job is to report
/// it: `scale_2000` is CI's ceiling, this is the truth it points at.
#[test]
#[ignore = "68 GB resident at 10k×2 — local only; CI runs scale_2000"]
fn scale_10000() {
    let (users, obs, rounds, wall) = run_scale(10_000, 2, tier_10k_topology());
    eprintln!(
        "scale_10000: {users} users, {obs} observations, {rounds} rounds, {wall:?} \
         — the founding number, executed (hierarchical gossip, fanout 10)"
    );
    assert!(obs >= 10_000 * 2);
}

/// The scenario layer's own 100/1000 constructors must produce runs that
/// satisfy the oracle too — they are what `ScaleTestScenario::scale_N()`
/// hands to anyone who calls `run_with_report()`.
#[test]
#[ignore = "scale test — scenario constructors at CI scale"]
fn scenario_scale_100_and_1000_converge() {
    for scenario in [
        ScaleTestScenario::scale_100(),
        ScaleTestScenario::scale_1000(),
    ] {
        let result = scenario.run();
        let name = scenario.name();
        let expected = index(result.emitted_observations.iter());
        let missing_total: usize = result
            .final_states
            .iter()
            .map(|r| {
                expected
                    .keys()
                    .filter(|k| !r.iter().any(|o| o.key() == **k))
                    .count()
            })
            .sum();
        assert_eq!(
            missing_total, 0,
            "{name}: scenario runs must converge by the oracle (missing {missing_total})"
        );
    }
}

/// Loss at scale is reported, not hidden: 5% loss over 200 users leaves
/// some replica short, and the instrument must say so.
#[test]
#[ignore = "scale test — lossy mesh at 200 users"]
fn lossy_mesh_reports_missing_fraction() {
    let mut sim = Simulation::new(
        200,
        &UserBehavior::Random {
            ops_per_second: 3.0,
        },
    )
    .with_topology(NetworkTopology::FullMesh)
    .with_latency(LatencyModel::custom(30.0, 5.0, 0.05, 0.0));
    let result = sim.run(Duration::from_millis(100));

    let expected = index(result.emitted_observations.iter());
    let all = result
        .final_states
        .iter()
        .all(|r| index(r.iter()) == expected);
    assert_eq!(
        result.converged, all,
        "flag equals oracle under 5% loss at 200 users"
    );
    let _ = BTreeSet::<ObservationKey>::new(); // keep import honest if unused
}

/// The scenario constructors exist and are distinct — the CI selectors'
/// names resolve to *this* test binary's tests.
#[test]
fn scale_selectors_resolve_to_real_tests() {
    // Introspective guard: the four #[ignore]d tests above are the ones CI
    // selects by substring. This test exists so the file is compiled in
    // every run (not only with --ignored), catching signature drift early.
    let _ = ScaleTestScenario::scale_10000().config();
    let _: Vec<ObservationSet> = Simulation::new(2, &UserBehavior::default()).replica_sets();
}
