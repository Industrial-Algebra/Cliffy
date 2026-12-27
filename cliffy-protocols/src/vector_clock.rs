// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorClock {
    pub clocks: HashMap<Uuid, u64>,
}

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

    /// Whether this clock is strictly before `other`: no entry of this
    /// clock is greater than `other`'s, and at least one is smaller. Two
    /// concurrent clocks are not before each other — the non-strict order
    /// is [`at_or_before`](Self::at_or_before).
    #[must_use]
    pub fn happens_before(&self, other: &Self) -> bool {
        let mut has_smaller = false;

        // Check all entries in other
        for (&node_id, &other_time) in &other.clocks {
            let self_time = *self.clocks.get(&node_id).unwrap_or(&0);
            if self_time > other_time {
                return false;
            }
            if self_time < other_time {
                has_smaller = true;
            }
        }

        // Check entries in self that aren't in other
        for (&node_id, &self_time) in &self.clocks {
            if !other.clocks.contains_key(&node_id) {
                // self has a non-zero entry that other doesn't have (implicitly 0)
                if self_time > 0 {
                    return false;
                }
            }
        }

        has_smaller
    }

    /// Whether this clock is at or before `other`: no entry of this clock
    /// is greater than `other`'s. The non-strict form of
    /// [`happens_before`](Self::happens_before), and reflexive.
    #[must_use]
    pub fn at_or_before(&self, other: &Self) -> bool {
        self.happens_before(other) || self == other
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
