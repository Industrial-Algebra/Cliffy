// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorClock {
    pub clocks: HashMap<Uuid, u64>,
}

/// Equality as clocks: two clocks are equal when they hold the same ticks.
/// A zero entry is an absent one, so `{a: 1, b: 0}` **is** equal to
/// `{a: 1}` — the way every comparison in this crate reads a clock. For
/// the maps themselves, compare [`VectorClock::clocks`].
impl PartialEq for VectorClock {
    fn eq(&self, other: &Self) -> bool {
        self.same_ticks(other)
    }
}

impl Eq for VectorClock {}

impl Default for VectorClock {
    fn default() -> Self {
        Self::new()
    }
}

impl VectorClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            clocks: HashMap::new(),
        }
    }

    pub fn tick(&mut self, node_id: Uuid) {
        *self.clocks.entry(node_id).or_insert(0) += 1;
    }

    pub fn update(&mut self, other: &Self) {
        for (&node_id, &timestamp) in &other.clocks {
            let current = self.clocks.entry(node_id).or_insert(0);
            *current = (*current).max(timestamp);
        }
    }

    /// A clock's count for `node` — zero when it has no entry.
    #[must_use]
    pub fn get(&self, node: Uuid) -> u64 {
        self.clocks.get(&node).copied().unwrap_or(0)
    }

    /// Whether this clock is at or before `other`: no count of this clock
    /// is greater than `other`'s. An absent entry is zero, so a zero entry
    /// changes nothing — `{a: 1, b: 0}` is at or before `{a: 1}`, exactly
    /// as `{a: 1}` is. Reflexive; the non-strict form of
    /// [`happens_before`](Self::happens_before).
    #[must_use]
    pub fn at_or_before(&self, other: &Self) -> bool {
        self.clocks
            .iter()
            .all(|(&node, &count)| count <= other.get(node))
    }

    /// Whether this clock holds exactly the ticks `other` holds: each at
    /// or before the other. What [`PartialEq`] is; by name, for the reader
    /// who wants the ticks said outright.
    #[must_use]
    pub fn same_ticks(&self, other: &Self) -> bool {
        self.at_or_before(other) && other.at_or_before(self)
    }

    /// Whether this clock is strictly before `other`: at or before it, and
    /// not the other way round. Two concurrent clocks are not before each
    /// other; neither are two that differ only in zero entries.
    #[must_use]
    pub fn happens_before(&self, other: &Self) -> bool {
        self.at_or_before(other) && !other.at_or_before(self)
    }

    /// Whether this clock has no tick: no non-zero entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clocks.values().all(|&t| t == 0)
    }

    #[must_use]
    pub fn concurrent(&self, other: &Self) -> bool {
        !self.happens_before(other) && !other.happens_before(self)
    }

    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut result = self.clone();
        result.update(other);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(entries: &[(Uuid, u64)]) -> VectorClock {
        let mut clock = VectorClock::new();
        for &(node, n) in entries {
            clock.clocks.insert(node, n);
        }
        clock
    }

    // A clock is its ticks. A zero entry is the absence of a tick, not a
    // tick of size zero: public and deserialized clocks carry both forms,
    // and no decision may depend on which one a sender used. (Round 4,
    // R4.1: `at_or_before` compared structurally for equality, so
    // `{a:1, b:0}` was neither before nor at-or-before `{a:1}`, and
    // `{b:0}` was not at or before `{}`.)
    #[test]
    fn zero_entries_are_absent_entries() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let a1 = clock(&[(a, 1)]);
        let a1_b0 = clock(&[(a, 1), (b, 0)]);
        let b0 = clock(&[(b, 0)]);
        let empty = VectorClock::new();

        assert!(b0.is_empty());
        assert!(b0.at_or_before(&empty) && empty.at_or_before(&b0));
        assert!(!b0.happens_before(&empty) && !empty.happens_before(&b0));
        assert!(
            b0.same_ticks(&empty)
                && a1_b0.same_ticks(&a1)
                && !a1.same_ticks(&clock(&[(a, 1), (b, 1)]))
        );
        assert!(a1_b0.at_or_before(&a1) && a1.at_or_before(&a1_b0));
        assert!(!a1_b0.happens_before(&a1) && !a1.happens_before(&a1_b0));
        assert!(
            !a1_b0.at_or_before(&b0),
            "a real tick is not covered by a zero entry"
        );
        assert!(!a1_b0.is_empty());

        // Through the wire, as a peer would send it.
        let wire = serde_json::to_string(&a1_b0).unwrap();
        let back: VectorClock = serde_json::from_str(&wire).unwrap();
        assert!(back.at_or_before(&a1) && a1.at_or_before(&back));
    }

    // Equality is the ticks. (Round 4 made `==` structural and left the
    // by-value comparison to `same_ticks`; round 5, Q1: every reader of a
    // clock wants the ticks, and a store that compared padded clocks
    // structurally refused its own seed back — see `storage.rs`.)
    #[test]
    fn equal_clocks_hold_the_same_ticks() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let a1 = clock(&[(a, 1)]);
        let a1_b0 = clock(&[(a, 1), (b, 0)]);
        let b0 = clock(&[(b, 0)]);
        let empty = VectorClock::new();

        assert_eq!(a1_b0, a1);
        assert_eq!(b0, empty);
        assert_eq!(VectorClock::new(), VectorClock::default());
        assert_ne!(a1_b0, clock(&[(a, 2)]));
        assert_ne!(a1_b0, a1.merge(&clock(&[(b, 1)])));
        assert!(
            a1_b0.same_ticks(&a1),
            "the by-name form of the same comparison"
        );

        // The maps are not the clocks.
        assert_ne!(a1_b0.clocks, a1.clocks);
        assert_eq!(a1_b0.clocks, clock(&[(a, 1), (b, 0)]).clocks);
    }
}
