// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Every code sample in `README.md`, compiled and run. The README is a
//! contract; before WS-L it documented an API (`Scenario::builder`,
//! `convergence_rate()`, `p99_latency_ms()`, `Topology::full_mesh(n)`,
//! an async `run().await`) that did not exist in any version of the crate.
//! A README nobody compiles is fiction. These tests make it falsifiable.

use cliffy_loadtest::{LatencyModel, NetworkTopology, ReportFormat, Simulation, UserBehavior};
use cliffy_test::error::GeometricError;
use cliffy_test::result::TestResult;
use std::time::Duration;

/// README "Quick start" + "Check a per-replica invariant" (blocks share `result`).
#[test]
fn quick_start_and_invariant() {
    let mut sim = Simulation::new(
        50,
        &UserBehavior::Random {
            ops_per_second: 10.0,
        },
    )
    .with_topology(NetworkTopology::FullMesh)
    .with_latency(LatencyModel::local());

    let result = sim.run_until_converged(Duration::from_secs(60), 4);

    assert!(result.converged);
    assert_eq!(result.replicas_missing_any(), 0);
    let _ = format!(
        "{} users, {} observations, {} sync rounds, {:?}",
        result.user_count,
        result.emitted_observations.len(),
        result.convergence_metrics.sync_rounds,
        result.total_duration
    );

    let report = result.verify_replicas("non-empty", |replica| {
        if replica.is_empty() {
            TestResult::Fail(GeometricError::new(1.0, "empty replica"))
        } else {
            TestResult::Pass
        }
    });
    assert!(report.verified);
}

/// README "Pre-built scale scenarios".
#[test]
fn scenarios_block() {
    let report = cliffy_loadtest::scenarios::ScaleTestScenario::scale_100().run_with_report();
    let _ = report.format(ReportFormat::Markdown);
}

/// README "Network topologies".
#[test]
fn topologies_block() {
    // Every topology the README names is a real variant, and each one
    // gives node 0 at least one peer at 100 nodes.
    let topologies = [
        NetworkTopology::FullMesh,
        NetworkTopology::Star {
            coordinator_index: 0,
        },
        NetworkTopology::Ring,
        NetworkTopology::Hierarchical {
            fanout: 10,
            levels: 3,
        },
    ];
    for topology in &topologies {
        assert!(
            !topology.get_peers(1, 100).is_empty(),
            "{topology:?}: node 1 has peers"
        );
    }
    let lossy = LatencyModel::custom(30.0, 5.0, 0.05, 0.0);
    // Exact bits, not `==`: stable clippy denies float_cmp.
    assert_eq!(lossy.loss_rate.to_bits(), 0.05_f64.to_bits());
}
