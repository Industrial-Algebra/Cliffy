// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Anti-entropy delta shipping (`delta_from` / `merge_delta`): the gossip
//! form of the union join. A delta must be exactly the receiver's missing
//! entries, applying it must equal a full merge, and an up-to-date peer
//! must receive an EMPTY delta (the O(1)-in-payload property that makes
//! gossip affordable at scale — WS-L).

use cliffy_protocols::observation::{Observation, ObservationSet};
use uuid::Uuid;

fn scalar(pid: u128, seq: u64, v: f64) -> Observation {
    Observation::new_scalar(Uuid::from_u128(pid), seq, v)
}

#[test]
fn delta_is_exactly_the_missing_entries() {
    let mut a = ObservationSet::new();
    let mut b = ObservationSet::new();
    for seq in 0..5 {
        a.insert(scalar(1, seq, seq as f64));
    }
    for seq in 0..2 {
        b.insert(scalar(1, seq, seq as f64));
    }
    let delta = a.delta_from(&b);
    let keys: Vec<_> = delta.iter().map(Observation::key).collect();
    assert_eq!(
        keys,
        vec![
            (Uuid::from_u128(1), 2),
            (Uuid::from_u128(1), 3),
            (Uuid::from_u128(1), 4)
        ]
    );
}

#[test]
fn up_to_date_peer_receives_empty_delta() {
    let mut a = ObservationSet::new();
    for seq in 0..10 {
        a.insert(scalar(7, seq, seq as f64));
    }
    let mut b = a.clone();
    b.merge(&a);
    assert!(a.delta_from(&b).is_empty(), "b holds everything a has");
    assert!(b.delta_from(&a).is_empty(), "and vice versa");
}

#[test]
fn merge_delta_equals_full_merge() {
    // Two disjoint-origin sets with overlapping key ranges.
    let mut a0 = ObservationSet::new();
    let mut b0 = ObservationSet::new();
    for seq in 0..8 {
        a0.insert(scalar(3, seq, (seq as f64) * 0.5));
    }
    for seq in 4..12 {
        b0.insert(scalar(4, seq, (seq as f64) * 0.25));
    }

    // Reference: full union merge, both directions.
    let mut ref_a = a0.clone();
    ref_a.merge(&b0);
    let mut ref_b = b0.clone();
    ref_b.merge(&a0);

    // Subject: delta shipping, one exchange in each direction.
    let mut a = a0.clone();
    let mut b = b0.clone();
    assert!(b.merge_delta(&a.delta_from(&b)));
    assert!(a.merge_delta(&b.delta_from(&a)));

    assert_eq!(a.len(), ref_a.len());
    assert_eq!(b.len(), ref_b.len());
    assert_eq!(a.len(), 16);
    // Every key in the reference is held by the delta-merged replica.
    for obs in ref_a.iter() {
        assert!(a.contains(&obs.key()));
        assert!(b.contains(&obs.key()));
    }
    // Idempotence: a second exchange ships nothing.
    assert!(!b.merge_delta(&a.delta_from(&b)));
    assert!(!a.merge_delta(&b.delta_from(&a)));
}
