// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! The storage example of `README.md`, as a test: the README is not
//! doctested, so its claims are pinned here instead.

use cliffy_core::GA3;
use cliffy_protocols::storage::{recover_state, GeometricStore, MemoryStore};
use cliffy_protocols::{StateDelta, VectorClock};

#[test]
fn readme_storage_example() {
    let mut store = MemoryStore::new();
    let node = uuid::Uuid::new_v4();

    // Seed: no operation is applied without a snapshot to apply it to
    let from_clock = VectorClock::new();
    store.save_snapshot(&GA3::scalar(1.0), &from_clock).unwrap();

    // One operation, computed on the seeded state
    let mut to_clock = from_clock.clone();
    to_clock.tick(node);
    let delta = StateDelta::between(
        &GA3::scalar(1.0),
        &GA3::scalar(2.0),
        from_clock.clone(),
        to_clock,
        node,
    )
    .unwrap();
    store.append_operation(delta).unwrap();

    // The state according to the log
    let recovered = recover_state(&store).unwrap().unwrap();
    assert_eq!(recovered.state.scalar_part(), 2.0);
}
