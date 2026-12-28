// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! The store in a browser: seed, append, recover, compact.
//!
//! `cliffy-protocols` compiles for `wasm32-unknown-unknown`, where there is
//! no system clock — `SystemTime::now` panics ("time not implemented on
//! this platform"). Until review round 5 (R5.4) seeding a store stamped its
//! snapshot with exactly that call, so the one operation a store needs
//! before any other panicked in every browser, and the green browser suite
//! never noticed: it did not use the store.
//!
//! Run with `wasm-pack test --headless --chrome` and `-- --firefox`.

#![cfg(target_arch = "wasm32")]

use cliffy_core::GA3;
use cliffy_protocols::delta::StateDelta;
use cliffy_protocols::storage::{recover_state, GeometricStore, MemoryStore, MemoryStoreConfig};
use cliffy_protocols::VectorClock;
use uuid::Uuid;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

fn ticked(node: Uuid, n: u64) -> VectorClock {
    let mut clock = VectorClock::new();
    for _ in 0..n {
        clock.tick(node);
    }
    clock
}

// The seed, an operation, both recovery paths, a compaction — with the
// default configuration, which on this target has no wall clock.
#[wasm_bindgen_test]
fn a_store_seeds_appends_recovers_and_compacts_in_a_browser() {
    let node = Uuid::nil();
    let mut store = MemoryStore::new();
    store
        .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
        .expect("the seed");
    let delta = StateDelta::additive(GA3::scalar(1.0), VectorClock::new(), ticked(node, 1), node);
    store.append_operation(delta).expect("applicable");

    let recovered = recover_state(&store).expect("replays").expect("seeded");
    assert_eq!(recovered.state.scalar_part(), 2.0);
    assert_eq!(recovered.operations_replayed, 1);
    assert_eq!(recovered.clock, ticked(node, 1));
    assert_eq!(
        store.get_current_state().unwrap().unwrap().scalar_part(),
        2.0
    );

    let snapshot = store.compact().expect("there is a snapshot to replay from");
    assert_eq!(snapshot.state.scalar_part(), 2.0);
    assert_eq!(snapshot.clock, ticked(node, 1));
    // No wall clock on this target: the stamp says so, and the id orders.
    assert_eq!(snapshot.timestamp, 0);
    assert_eq!(store.stats().operation_count, 0);
    assert_eq!(
        recover_state(&store).unwrap().unwrap().state.scalar_part(),
        2.0
    );
}

// A build that has a clock supplies it: the stamp is the configured
// clock's reading.
#[wasm_bindgen_test]
fn snapshots_are_stamped_by_the_configured_clock() {
    let clock = MemoryStoreConfig {
        now_ms: || js_sys::Date::now() as u64,
        ..MemoryStoreConfig::default()
    };
    let mut store = MemoryStore::with_config(clock);
    store
        .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
        .expect("the seed");
    let stamp = store.load_latest_snapshot().unwrap().timestamp;
    assert!(
        stamp > 1_600_000_000_000,
        "milliseconds since the epoch: {stamp}"
    );
}
