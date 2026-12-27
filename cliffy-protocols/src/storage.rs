// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Persistence layer for geometric state and operation history
//!
//! This module provides traits and implementations for persisting
//! geometric state with operation history, enabling recovery and
//! offline support.
//!
//! # Storage Strategy
//!
//! The storage layer uses a hybrid approach:
//! - **Snapshots**: Full state at specific points in time
//! - **Operations**: Log of operations since last snapshot
//!
//! Recovery: Load latest snapshot, then replay operations.
//!
//! # Example
//!
//! ```rust
//! use cliffy_protocols::storage::{GeometricStore, MemoryStore, Snapshot};
//! use cliffy_protocols::VectorClock;
//! use cliffy_core::GA3;
//!
//! // Create in-memory store
//! let mut store = MemoryStore::new();
//!
//! // Save a snapshot
//! let state = GA3::scalar(42.0);
//! let clock = VectorClock::new();
//! store.save_snapshot(&state, &clock);
//!
//! // Load it back
//! let snapshot = store.load_latest_snapshot();
//! assert!(snapshot.is_some());
//! ```

use crate::delta::{DeltaApplyError, StateDelta};
use crate::serde_ga3;
use crate::VectorClock;
use cliffy_core::GA3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Whether `clock` covers an operation that ended at `to_clock`: the
/// operation is already part of the state `clock` describes. It is when
/// `clock` has every tick of `to_clock`. The empty clock carries no tick,
/// so nothing covers an operation without one.
fn is_covered(to_clock: &VectorClock, clock: &VectorClock) -> bool {
    !to_clock.is_empty() && to_clock.at_or_before(clock)
}

/// A snapshot of the geometric state at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// The state at this snapshot
    #[serde(with = "serde_ga3")]
    pub state: GA3,
    /// Vector clock at this snapshot
    pub clock: VectorClock,
    /// Snapshot ID (monotonically increasing)
    pub id: u64,
    /// Timestamp when snapshot was taken (ms since epoch)
    pub timestamp: u64,
}

/// A stored operation for replay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredOperation {
    /// The operation (as a delta)
    pub delta: StateDelta,
    /// Sequence number (for ordering)
    pub sequence: u64,
    /// Whether this operation has been compacted
    pub compacted: bool,
}

/// Trait for geometric state persistence.
///
/// Implementations may target different backends:
/// - `MemoryStore`: In-memory (for testing)
/// - `IndexedDbStore`: Browser `IndexedDB` (for WASM)
/// - `FileStore`: File system (for native)
pub trait GeometricStore {
    /// Save a state snapshot.
    fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock);

    /// Load the latest snapshot.
    fn load_latest_snapshot(&self) -> Option<Snapshot>;

    /// Load a specific snapshot by ID.
    fn load_snapshot(&self, id: u64) -> Option<Snapshot>;

    /// Append an operation to the log.
    ///
    /// Append an operation, validated against the state and the clock the
    /// log will apply it to.
    ///
    /// Refuses a delta that is not applicable, or that cannot be applied
    /// ([`DeltaApplyError`]), and leaves the store exactly as it was: what
    /// is acknowledged is in the log, and will be recovered.
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::NoState`] when the store holds no snapshot to
    /// apply against; [`DeltaApplyError::MissingPrerequisite`] when the
    /// replayed state's clock does not reach `delta.from_clock`;
    /// [`DeltaApplyError::DuplicateOperation`] when it already covers
    /// `delta.to_clock`; otherwise the [`DeltaApplyError`] that applying
    /// `delta` to the replayed state raises.
    fn append_operation(&mut self, delta: StateDelta) -> Result<(), DeltaApplyError>;

    /// All recorded operations that `clock` does not cover: the ones an
    /// observer at `clock` has not seen. An operation is covered when
    /// `clock` has every tick of its `to_clock` — it is concurrent with
    /// neither: an operation concurrent with `clock` is not covered, and an
    /// operation without a clock is never covered.
    fn operations_since(&self, clock: &VectorClock) -> Vec<StoredOperation>;

    /// Get all operations since a given sequence number.
    fn operations_since_sequence(&self, sequence: u64) -> Vec<StoredOperation>;

    /// Compact the operation log by creating a new snapshot.
    ///
    /// The snapshot is the replayed state — never a cached one — and its
    /// clock covers every operation it subsumes. Operations are discarded
    /// only once they are in that snapshot.
    fn compact(&mut self) -> Option<Snapshot>;

    /// Get storage statistics.
    fn stats(&self) -> StorageStats;

    /// Clear all stored data.
    fn clear(&mut self);
}

/// Statistics about stored data.
#[derive(Debug, Clone, Default)]
pub struct StorageStats {
    /// Number of snapshots stored
    pub snapshot_count: usize,
    /// Number of operations in the log
    pub operation_count: usize,
    /// Approximate total size in bytes
    pub total_size_bytes: usize,
    /// Operations since last snapshot
    pub pending_operations: usize,
}

/// In-memory implementation of `GeometricStore`.
///
/// Useful for testing and as a reference implementation.
#[derive(Debug, Default)]
pub struct MemoryStore {
    snapshots: Vec<Snapshot>,
    operations: VecDeque<StoredOperation>,
    next_snapshot_id: u64,
    next_sequence: u64,
    /// Configuration
    config: MemoryStoreConfig,
}

// There is deliberately no cached "current state" here. The log — the
// latest snapshot plus the operations causally after it — is the only
// source of truth: a cache that `save_snapshot` reset, and unseeded appends
// skipped, let compaction bake in a state the log did not support.

/// Configuration for `MemoryStore`.
#[derive(Debug, Clone)]
pub struct MemoryStoreConfig {
    /// Maximum number of snapshots to keep
    pub max_snapshots: usize,
    /// Maximum operations before auto-compact
    pub max_operations_before_compact: usize,
    /// Whether to auto-compact
    pub auto_compact: bool,
}

impl Default for MemoryStoreConfig {
    fn default() -> Self {
        Self {
            max_snapshots: 10,
            max_operations_before_compact: 1000,
            auto_compact: true,
        }
    }
}

impl MemoryStore {
    /// Create a new in-memory store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Create with custom configuration.
    #[must_use]
    pub fn with_config(config: MemoryStoreConfig) -> Self {
        Self {
            config,
            ..Default::default()
        }
    }

    /// Get the current state by replaying from snapshot.
    ///
    /// `Err` rather than a silently wrong state when a recorded delta fails
    /// to apply, or when the state it is applied to does not reach its
    /// `from_clock`. [`append_operation`](GeometricStore::append_operation)
    /// prevents both against the snapshot current at append time; a
    /// snapshot saved after it — [`save_snapshot`](GeometricStore::save_snapshot)
    /// is not validated against pending operations — can bring either
    /// about.
    ///
    /// # Errors
    /// The [`DeltaApplyError`] raised by the first recorded delta that is
    /// refused.
    pub fn get_current_state(&self) -> Result<Option<GA3>, DeltaApplyError> {
        self.replayed().map(|state| state.map(|(state, _)| state))
    }

    /// Replay `ops` on top of `snapshot` — the state and its clock
    /// according to a log.
    ///
    /// The clock starts at the snapshot's and advances to each applied
    /// operation's `to_clock`. In order: an operation the clock covers is
    /// skipped — it is in the snapshot, or was applied earlier in the log;
    /// one whose `from_clock` the clock does not reach is refused with
    /// [`DeltaApplyError::MissingPrerequisite`]; any other is applied.
    /// `None` without a snapshot.
    fn replay<'a>(
        snapshot: Option<&Snapshot>,
        ops: impl Iterator<Item = &'a StoredOperation>,
    ) -> Result<Option<(GA3, VectorClock)>, DeltaApplyError> {
        let Some(snapshot) = snapshot else {
            return Ok(None);
        };
        let mut state = snapshot.state.clone();
        let mut clock = snapshot.clock.clone();
        for op in ops {
            if is_covered(&op.delta.to_clock, &clock) {
                continue;
            }
            if !op.delta.from_clock.at_or_before(&clock) {
                return Err(DeltaApplyError::MissingPrerequisite);
            }
            crate::delta::apply_delta(&mut state, &op.delta)?;
            clock.update(&op.delta.to_clock);
        }
        Ok(Some((state, clock)))
    }

    /// The state and its clock according to the whole log.
    fn replayed(&self) -> Result<Option<(GA3, VectorClock)>, DeltaApplyError> {
        Self::replay(self.snapshots.last(), self.operations.iter())
    }

    /// Prune old snapshots beyond `max_snapshots`.
    fn prune_snapshots(&mut self) {
        while self.snapshots.len() > self.config.max_snapshots {
            self.snapshots.remove(0);
        }
    }

    /// Check if compaction is needed.
    fn should_compact(&self) -> bool {
        self.config.auto_compact
            && self.operations.len() >= self.config.max_operations_before_compact
    }
}

impl GeometricStore for MemoryStore {
    fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock) {
        let snapshot = Snapshot {
            state: state.clone(),
            clock: clock.clone(),
            id: self.next_snapshot_id,
            timestamp: current_timestamp_ms(),
        };
        self.next_snapshot_id += 1;
        self.snapshots.push(snapshot);
        self.prune_snapshots();
    }

    fn load_latest_snapshot(&self) -> Option<Snapshot> {
        self.snapshots.last().cloned()
    }

    fn load_snapshot(&self, id: u64) -> Option<Snapshot> {
        self.snapshots.iter().find(|s| s.id == id).cloned()
    }

    fn append_operation(&mut self, delta: StateDelta) -> Result<(), DeltaApplyError> {
        // Validate against the state and clock the log will apply it to —
        // replayed, not cached — and before anything is recorded, so a
        // refusal leaves the store exactly as it was. A delta whose
        // predecessor is not in the log is inapplicable; one whose tick the
        // log already covers was applied, or reuses a tick.
        let Some((mut next, clock)) = self.replayed()? else {
            return Err(DeltaApplyError::NoState);
        };
        if !delta.from_clock.at_or_before(&clock) {
            return Err(DeltaApplyError::MissingPrerequisite);
        }
        if is_covered(&delta.to_clock, &clock) {
            return Err(DeltaApplyError::DuplicateOperation);
        }
        crate::delta::apply_delta(&mut next, &delta)?;

        self.operations.push_back(StoredOperation {
            delta,
            sequence: self.next_sequence,
            compacted: false,
        });
        self.next_sequence += 1;

        // Auto-compact if needed
        if self.should_compact() {
            self.compact();
        }
        Ok(())
    }

    fn operations_since(&self, clock: &VectorClock) -> Vec<StoredOperation> {
        self.operations
            .iter()
            .filter(|op| !is_covered(&op.delta.to_clock, clock))
            .cloned()
            .collect()
    }

    fn operations_since_sequence(&self, sequence: u64) -> Vec<StoredOperation> {
        self.operations
            .iter()
            .filter(|op| op.sequence >= sequence)
            .cloned()
            .collect()
    }

    fn compact(&mut self) -> Option<Snapshot> {
        // Nothing to compact without a snapshot to replay from.
        self.snapshots.last()?;
        // The state and clock according to the log. A log that does not
        // replay is not compactable: nothing is dropped, and `None` says
        // so.
        let (state, clock) = self.replayed().ok()??;
        // The snapshot's clock covers exactly what it subsumes.
        self.save_snapshot(&state, &clock);

        // Clear operations (they're now in the snapshot)
        self.operations.clear();

        self.load_latest_snapshot()
    }

    fn stats(&self) -> StorageStats {
        let pending = if let Some(snapshot) = self.snapshots.last() {
            self.operations_since(&snapshot.clock).len()
        } else {
            self.operations.len()
        };

        StorageStats {
            snapshot_count: self.snapshots.len(),
            operation_count: self.operations.len(),
            total_size_bytes: self.estimate_size(),
            pending_operations: pending,
        }
    }

    fn clear(&mut self) {
        self.snapshots.clear();
        self.operations.clear();
        self.next_snapshot_id = 0;
        self.next_sequence = 0;
    }
}

impl MemoryStore {
    fn estimate_size(&self) -> usize {
        // Rough estimate: 64 bytes per snapshot, 96 bytes per operation
        self.snapshots.len() * 64 + self.operations.len() * 96
    }
}

/// Get current timestamp in milliseconds since epoch.
fn current_timestamp_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A recovery result from loading stored state.
#[derive(Debug)]
pub struct RecoveryResult {
    /// The recovered state
    pub state: GA3,
    /// The recovered clock
    pub clock: VectorClock,
    /// Number of operations applied (not those the clock already covered)
    pub operations_replayed: usize,
    /// The snapshot ID used as base
    pub base_snapshot_id: Option<u64>,
}

/// Recover state from a store.
///
/// Loads the latest snapshot and replays the recorded operations on it, in
/// order, under the clock of the state each is applied to: one the clock
/// covers is skipped, one whose `from_clock` the clock does not reach is
/// refused, any other is applied and advances the clock.
/// `Ok(None)` when there is no snapshot; `Err` rather than a silently
/// wrong state.
///
/// # Errors
///
/// The [`DeltaApplyError`] raised by the first recorded operation that is
/// refused.
pub fn recover_state(
    store: &impl GeometricStore,
) -> Result<Option<RecoveryResult>, DeltaApplyError> {
    let Some(snapshot) = store.load_latest_snapshot() else {
        return Ok(None);
    };
    let mut state = snapshot.state.clone();
    let mut clock = snapshot.clock.clone();

    let ops = store.operations_since_sequence(0);
    let mut ops_count = 0;

    for op in ops {
        if is_covered(&op.delta.to_clock, &clock) {
            continue;
        }
        if !op.delta.from_clock.at_or_before(&clock) {
            return Err(DeltaApplyError::MissingPrerequisite);
        }
        crate::delta::apply_delta(&mut state, &op.delta)?;
        clock.update(&op.delta.to_clock);
        ops_count += 1;
    }

    Ok(Some(RecoveryResult {
        state,
        clock,
        operations_replayed: ops_count,
        base_snapshot_id: Some(snapshot.id),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_memory_store_snapshot() {
        let mut store = MemoryStore::new();

        let state = GA3::scalar(42.0);
        let clock = VectorClock::new();

        store.save_snapshot(&state, &clock);

        let loaded = store.load_latest_snapshot().unwrap();
        assert!((loaded.state.scalar_part() - 42.0).abs() < 1e-10);
    }

    #[test]
    fn test_memory_store_operations() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        // Save initial snapshot
        let state = GA3::scalar(10.0);
        let mut clock = VectorClock::new();
        store.save_snapshot(&state, &clock);

        // Append operations
        clock.tick(node_id);
        let delta =
            StateDelta::additive(GA3::scalar(5.0), VectorClock::new(), clock.clone(), node_id);
        store
            .append_operation(delta)
            .expect("additive deltas are applicable");

        // Check operations
        let ops = store.operations_since(&VectorClock::new());
        assert_eq!(ops.len(), 1);
    }

    #[test]
    fn test_recovery() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        // Save initial snapshot
        let state = GA3::scalar(10.0);
        let mut clock = VectorClock::new();
        store.save_snapshot(&state, &clock);

        // Append some operations
        clock.tick(node_id);
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(5.0),
                VectorClock::new(),
                clock.clone(),
                node_id,
            ))
            .expect("additive deltas are applicable");

        clock.tick(node_id);
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(3.0),
                VectorClock::new(),
                clock.clone(),
                node_id,
            ))
            .expect("additive deltas are applicable");

        // Recover
        let result = recover_state(&store)
            .expect("the recorded log replays")
            .unwrap();

        // Should be 10 + 5 + 3 = 18
        assert!((result.state.scalar_part() - 18.0).abs() < 1e-10);
        assert_eq!(result.operations_replayed, 2);
    }

    #[test]
    fn test_compaction() {
        let config = MemoryStoreConfig {
            max_snapshots: 5,
            max_operations_before_compact: 3,
            auto_compact: true,
        };
        let mut store = MemoryStore::with_config(config);
        let node_id = Uuid::new_v4();

        // Save initial state
        let state = GA3::scalar(0.0);
        let mut clock = VectorClock::new();
        store.save_snapshot(&state, &clock);

        // Add operations until auto-compact triggers
        for i in 1..=5 {
            clock.tick(node_id);
            store
                .append_operation(StateDelta::additive(
                    GA3::scalar(f64::from(i)),
                    VectorClock::new(),
                    clock.clone(),
                    node_id,
                ))
                .expect("additive deltas are applicable");
        }

        // After auto-compact, operations should be cleared
        // and a new snapshot created
        assert!(store.operations.len() < 5);
        assert!(store.snapshots.len() >= 2);
    }

    #[test]
    fn test_stats() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        let state = GA3::scalar(0.0);
        let mut clock = VectorClock::new();
        store.save_snapshot(&state, &clock);

        clock.tick(node_id);
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(1.0),
                VectorClock::new(),
                clock.clone(),
                node_id,
            ))
            .expect("additive deltas are applicable");

        let stats = store.stats();
        assert_eq!(stats.snapshot_count, 1);
        assert_eq!(stats.operation_count, 1);
    }

    #[test]
    fn test_clear() {
        let mut store = MemoryStore::new();

        store.save_snapshot(&GA3::scalar(1.0), &VectorClock::new());
        assert!(store.load_latest_snapshot().is_some());

        store.clear();
        assert!(store.load_latest_snapshot().is_none());
    }

    #[test]
    fn test_snapshot_pruning() {
        let config = MemoryStoreConfig {
            max_snapshots: 3,
            max_operations_before_compact: 1000,
            auto_compact: false,
        };
        let mut store = MemoryStore::with_config(config);

        // Save more snapshots than max
        for i in 0..5 {
            store.save_snapshot(&GA3::scalar(f64::from(i)), &VectorClock::new());
        }

        // Should only keep last 3
        assert_eq!(store.snapshots.len(), 3);
    }

    // An inapplicable delta is refused before anything is recorded —
    // state, log and clock are exactly as they were. (The 0.4.0 store
    // applied any delta; the `exp` fallback then corrupted the state.)
    #[test]
    fn inapplicable_delta_is_refused_and_leaves_the_store_unchanged() {
        let node = Uuid::new_v4();
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(1.0), &VectorClock::new());
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(4.0),
                VectorClock::new(),
                VectorClock::new(),
                node,
            ))
            .expect("additive deltas are applicable");
        let state_before = store
            .get_current_state()
            .expect("the recorded log replays")
            .unwrap();
        let ops_before = store.operations_since_sequence(0).len();
        let snapshots_before = store.stats().snapshot_count;

        let mut to_clock = VectorClock::new();
        to_clock.tick(node);
        let refused =
            StateDelta::compressed(GA3::scalar(710.0), VectorClock::new(), to_clock, node);
        assert_eq!(
            store.append_operation(refused),
            Err(DeltaApplyError::CompressedExpFailed)
        );

        let state_after = store
            .get_current_state()
            .expect("the recorded log replays")
            .unwrap();
        assert_eq!(
            state_after.scalar_part().to_bits(),
            state_before.scalar_part().to_bits()
        );
        assert_eq!(store.operations_since_sequence(0).len(), ops_before);
        assert_eq!(store.stats().snapshot_count, snapshots_before);
    }

    fn ticked(node: Uuid, n: u64) -> VectorClock {
        let mut clock = VectorClock::new();
        for _ in 0..n {
            clock.tick(node);
        }
        clock
    }

    fn plus_one(from: VectorClock, to: VectorClock, node: Uuid) -> StateDelta {
        StateDelta::additive(GA3::scalar(1.0), from, to, node)
    }

    fn scalar(state: Result<Option<GA3>, DeltaApplyError>) -> Option<f64> {
        state.expect("the log replays").map(|g| g.scalar_part())
    }

    // Concurrent operations are part of the state — with and without
    // compaction, through both replay paths. (Round 3, R3.3.) Two `+1`
    // operations from one base, one per node, are concurrent: neither
    // `to_clock` is before the other. Replay applied only operations
    // strictly after the snapshot's clock, so the second one was never
    // applied — acknowledged, and then dropped by the next compaction as
    // "covered", which it was not.
    #[test]
    fn concurrent_operations_are_recovered() {
        let nodes = [Uuid::nil(), Uuid::from_u128(1), Uuid::from_u128(2)];
        for threshold in [1, 2, 10] {
            let mut store = MemoryStore::with_config(MemoryStoreConfig {
                max_operations_before_compact: threshold,
                ..MemoryStoreConfig::default()
            });
            store.save_snapshot(&GA3::scalar(1.0), &VectorClock::new());
            let mut covered = VectorClock::new();
            for (i, &node) in nodes.iter().enumerate() {
                store
                    .append_operation(plus_one(VectorClock::new(), ticked(node, 1), node))
                    .expect("applicable");
                covered.update(&ticked(node, 1));
                let expected = 2.0 + i as f64;
                assert_eq!(
                    scalar(store.get_current_state()),
                    Some(expected),
                    "threshold {threshold}, {i}"
                );
                let recovered = recover_state(&store).expect("replays").unwrap();
                assert_eq!(
                    recovered.state.scalar_part(),
                    expected,
                    "threshold {threshold}, {i}"
                );
                assert_eq!(recovered.clock, covered, "threshold {threshold}, {i}");
            }
        }
    }

    // The same without compaction, on a snapshot that already holds one
    // side: seeded from a peer at `{a:1}`, then the concurrent `{b:1}`
    // arrives. (Round 3, R3.3.)
    #[test]
    fn a_concurrent_operation_on_a_snapshot_holding_the_other_is_recovered() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(1.0), &ticked(a, 1));
        store
            .append_operation(plus_one(VectorClock::new(), ticked(b, 1), b))
            .expect("applicable");
        assert_eq!(scalar(store.get_current_state()), Some(2.0));
        assert_eq!(store.operations_since(&ticked(a, 1)).len(), 1);
        assert_eq!(store.stats().pending_operations, 1);
        let recovered = recover_state(&store).expect("replays").unwrap();
        assert_eq!(recovered.state.scalar_part(), 2.0);
        assert_eq!(recovered.clock, ticked(a, 1).merge(&ticked(b, 1)));
        let snapshot = store.compact().expect("compactable");
        assert_eq!(snapshot.state.scalar_part(), 2.0);
        assert_eq!(snapshot.clock, ticked(a, 1).merge(&ticked(b, 1)));
        assert_eq!(scalar(store.get_current_state()), Some(2.0));
    }

    // An operation whose causal predecessor is not in the log is
    // inapplicable, and refused: nothing is recorded, and it is accepted
    // once the predecessor arrives. (Round 3, R3.4.)
    #[test]
    fn an_operation_whose_prerequisite_is_missing_is_refused() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(0.0), &VectorClock::new());
        assert_eq!(
            store.append_operation(plus_one(ticked(a, 1), ticked(a, 2), a)),
            Err(DeltaApplyError::MissingPrerequisite)
        );
        assert_eq!(store.stats().operation_count, 0);
        assert_eq!(scalar(store.get_current_state()), Some(0.0));

        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .expect("the prerequisite");
        store
            .append_operation(plus_one(ticked(a, 1), ticked(a, 2), a))
            .expect("applicable now");
        assert_eq!(scalar(store.get_current_state()), Some(2.0));
    }

    // A snapshot saved after an append is validated against nothing: it
    // can remove a pending operation's prerequisite. Replay then says so —
    // the log is neither replayed against a state the operation was not
    // computed from, nor compacted. (Round 3, R3.21.)
    #[test]
    fn a_replaced_snapshot_that_removes_a_prerequisite_makes_the_log_fail_to_replay() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(0.0), &ticked(a, 1));
        store
            .append_operation(plus_one(ticked(a, 1), ticked(a, 1).merge(&ticked(b, 1)), b))
            .expect("applicable against the snapshot current now");
        store.save_snapshot(&GA3::scalar(0.0), &VectorClock::new());

        assert_eq!(
            store.get_current_state().map(|_| ()),
            Err(DeltaApplyError::MissingPrerequisite)
        );
        assert_eq!(
            recover_state(&store).map(|_| ()),
            Err(DeltaApplyError::MissingPrerequisite)
        );
        assert!(store.compact().is_none(), "nothing is dropped");
        assert_eq!(store.stats().operation_count, 1);
    }

    // An operation with an empty `to_clock` carries no clock: nothing can
    // cover it, so it is applied — acknowledged, therefore recovered.
    // (Author's finding, round 3: every clock subsumes the empty clock, so
    // such an operation was recorded and never applied.)
    #[test]
    fn an_operation_with_an_empty_to_clock_is_applied() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(0.0), &ticked(a, 1));
        store
            .append_operation(plus_one(VectorClock::new(), VectorClock::new(), a))
            .expect("applicable");
        assert_eq!(scalar(store.get_current_state()), Some(1.0));
        assert_eq!(store.stats().pending_operations, 1);
        assert_eq!(
            recover_state(&store)
                .expect("replays")
                .unwrap()
                .state
                .scalar_part(),
            1.0
        );
        let snapshot = store.compact().expect("compactable");
        assert_eq!(snapshot.state.scalar_part(), 1.0);
        assert_eq!(scalar(store.get_current_state()), Some(1.0), "applied once");
    }

    // An operation the log's clock already covers was applied, or reuses a
    // tick: either way it is refused, and not applied twice. (Author's
    // finding, round 3: before a compaction it was applied a second time,
    // after one it was acknowledged and ignored.)
    #[test]
    fn an_operation_the_log_already_covers_is_refused() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(0.0), &VectorClock::new());
        let first = plus_one(VectorClock::new(), ticked(a, 1), a);
        store.append_operation(first.clone()).expect("applicable");
        assert_eq!(
            store.append_operation(first),
            Err(DeltaApplyError::DuplicateOperation)
        );
        assert_eq!(scalar(store.get_current_state()), Some(1.0));
        assert_eq!(store.stats().operation_count, 1);

        // The same operation against a snapshot that already holds its tick.
        let mut seeded = MemoryStore::new();
        seeded.save_snapshot(&GA3::scalar(1.0), &ticked(a, 1));
        assert_eq!(
            seeded.append_operation(plus_one(VectorClock::new(), ticked(a, 1), a)),
            Err(DeltaApplyError::DuplicateOperation)
        );
        assert_eq!(seeded.stats().operation_count, 0);
    }

    // Compaction snapshots the state according to the LOG — the latest
    // snapshot plus every operation causally after it — never a cached
    // one. (Round 2: `save_snapshot` reset the cache to the snapshot's own
    // state while operations newer than that snapshot sat in the log;
    // compaction then baked the cache in and dropped them. Two `+1`
    // operations over a snapshot of `1` compacted to `2`.)
    #[test]
    fn compaction_snapshots_the_log_not_a_cache() {
        let node = Uuid::new_v4();
        let mut store = MemoryStore::new();
        store.save_snapshot(&GA3::scalar(10.0), &VectorClock::new());
        let plus_one = |n: u64| {
            StateDelta::additive(GA3::scalar(1.0), VectorClock::new(), ticked(node, n), node)
        };
        store.append_operation(plus_one(1)).expect("applicable");
        // A second snapshot arrives with a clock the pending operation is
        // NOT after: the replay is `10 + 1 = 11` either way.
        store.save_snapshot(&GA3::scalar(5.0), &VectorClock::new());
        let replayed = store.get_current_state().expect("replays").unwrap();
        assert_eq!(replayed.scalar_part(), 6.0);

        store.append_operation(plus_one(2)).expect("applicable");
        let snapshot = store.compact().expect("there is a snapshot to replay from");
        assert_eq!(
            snapshot.state.scalar_part(),
            7.0,
            "5 + two pending operations"
        );
        assert_eq!(
            store
                .get_current_state()
                .expect("replays")
                .unwrap()
                .scalar_part(),
            7.0
        );
        let recovered = recover_state(&store).expect("replays").unwrap();
        assert_eq!(recovered.state.scalar_part(), 7.0);
        assert_eq!(
            recovered.clock,
            ticked(node, 2),
            "the snapshot's clock covers what it subsumed"
        );
    }

    // No snapshot, no state — for writes as for reads. An operation recorded
    // against nothing cannot be validated against the state it will later
    // meet; one such (`exp(709)` against a later snapshot of `10`) left the
    // log permanently unreplayable and uncompactable.
    #[test]
    fn append_without_a_snapshot_is_refused_and_records_nothing() {
        let node = Uuid::new_v4();
        let mut store = MemoryStore::new();
        let delta =
            StateDelta::additive(GA3::scalar(1.0), VectorClock::new(), ticked(node, 1), node);
        assert!(store.append_operation(delta).is_err());
        assert_eq!(store.stats().operation_count, 0);
        assert_eq!(
            store
                .get_current_state()
                .expect("no snapshot is not an error"),
            None
        );

        store.save_snapshot(&GA3::scalar(1.0), &VectorClock::new());
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(1.0),
                VectorClock::new(),
                ticked(node, 2),
                node,
            ))
            .expect("there is a state to apply against now");
        assert_eq!(store.stats().operation_count, 1);
    }

    #[test]
    fn test_get_current_state() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        // Save initial state
        let state = GA3::scalar(10.0);
        let mut clock = VectorClock::new();
        store.save_snapshot(&state, &clock);

        // Add operation
        clock.tick(node_id);
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(5.0),
                VectorClock::new(),
                clock.clone(),
                node_id,
            ))
            .expect("additive deltas are applicable");

        let current = store
            .get_current_state()
            .expect("the recorded log replays")
            .unwrap();
        assert!((current.scalar_part() - 15.0).abs() < 1e-10);
    }

    #[test]
    fn test_operations_since_sequence() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        store.save_snapshot(&GA3::scalar(0.0), &VectorClock::new());

        let mut clock = VectorClock::new();
        for _ in 0..5 {
            clock.tick(node_id);
            store
                .append_operation(StateDelta::additive(
                    GA3::scalar(1.0),
                    VectorClock::new(),
                    clock.clone(),
                    node_id,
                ))
                .expect("additive deltas are applicable");
        }

        let ops = store.operations_since_sequence(3);
        assert_eq!(ops.len(), 2); // sequences 3 and 4
    }
}
