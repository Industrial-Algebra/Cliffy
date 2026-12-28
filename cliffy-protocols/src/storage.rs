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
//! # What the log guarantees
//!
//! - **An operation is one tick of its source.** A delta's `to_clock` is
//!   its `from_clock` with its `source_node`'s count up by exactly one.
//!   Anything else is refused ([`DeltaApplyError::NotOneTick`]): a delta
//!   that claims two ticks cannot vouch for the first, and one that claims
//!   none can never be recognised as applied.
//! - **Clocks are their ticks.** A zero entry is an absent entry, in every
//!   comparison.
//! - **Replay is a function of the log.** From the snapshot, each recorded
//!   operation in turn is skipped when the state's clock covers it,
//!   refused when the clock does not reach its `from_clock`, and otherwise
//!   applied. So it does not depend on where along the log a snapshot was
//!   taken — a snapshot is accepted only when it covers a prefix of the
//!   log ([`DeltaApplyError::SnapshotNotPrefix`]) — and saving the
//!   recovered state, or compacting, changes nothing.
//! - **The state is not a CRDT merge.** Concurrent operations are composed
//!   in log order; a multiplication and an addition do not commute. A peer
//!   that needs a merge of two divergent logs needs the lattice, not this
//!   store.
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
//! store.save_snapshot(&state, &clock).unwrap();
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
/// so nothing covers an operation without one (the store records none —
/// see [`is_one_tick`]).
fn is_covered(to_clock: &VectorClock, clock: &VectorClock) -> bool {
    !to_clock.is_empty() && to_clock.at_or_before(clock)
}

/// Whether `delta` is one operation of its source: its `to_clock` is its
/// `from_clock` with the source's count up by exactly one, every other
/// count equal. The one shape under which a clock that covers `to_clock`
/// certifies that this operation — not merely an operation claiming the
/// same ticks — was applied.
fn is_one_tick(delta: &StateDelta) -> bool {
    let source = delta.source_node;
    delta.from_clock.get(source).checked_add(1) == Some(delta.to_clock.get(source))
        && delta
            .from_clock
            .clocks
            .keys()
            .chain(delta.to_clock.clocks.keys())
            .all(|&node| node == source || delta.to_clock.get(node) == delta.from_clock.get(node))
}

/// Replay's rule for one recorded operation, on a state whose clock is
/// `clock`: `Ok(false)` when the clock covers the operation (it is
/// skipped), `Ok(true)` when it is applied — the state and the clock
/// advance — and the refusal otherwise. The one place the rule lives;
/// [`MemoryStore::replay`], `append_operation` and [`recover_state`] all
/// use it.
fn step(
    state: &mut GA3,
    clock: &mut VectorClock,
    delta: &StateDelta,
) -> Result<bool, DeltaApplyError> {
    if !is_one_tick(delta) {
        return Err(DeltaApplyError::NotOneTick);
    }
    if is_covered(&delta.to_clock, clock) {
        return Ok(false);
    }
    if !delta.from_clock.at_or_before(clock) {
        return Err(DeltaApplyError::MissingPrerequisite);
    }
    crate::delta::apply_delta(state, delta)?;
    clock.update(&delta.to_clock);
    Ok(true)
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
    ///
    /// The snapshot becomes the base every recorded operation replays onto,
    /// so its clock must cover a prefix of the log: no operation it covers
    /// may follow one it does not. Otherwise the uncovered operations would
    /// be applied to a base that is not the state after them, and the log
    /// would mean something else than it did. Nothing is saved then.
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::SnapshotNotPrefix`] when the clock covers an
    /// operation that follows one it does not cover.
    fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock) -> Result<(), DeltaApplyError>;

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
    /// In this order: [`DeltaApplyError::NoState`] when the store holds no
    /// snapshot to apply against; [`DeltaApplyError::NotOneTick`] when the
    /// delta is not one tick of its source (`to_clock` is not `from_clock`
    /// with the source's count up by one — a delta without a clock, one
    /// that claims several ticks, or another node's);
    /// [`DeltaApplyError::DuplicateOperation`] when the replayed state's
    /// clock already covers `delta.to_clock`;
    /// [`DeltaApplyError::MissingPrerequisite`] when it does not reach
    /// `delta.from_clock`; otherwise the [`DeltaApplyError`] that applying
    /// `delta` to the replayed state raises.
    fn append_operation(&mut self, delta: StateDelta) -> Result<(), DeltaApplyError>;

    /// All recorded operations that `clock` does not cover: the ones an
    /// observer at `clock` has not seen. An operation is covered when
    /// `clock` has every tick of its `to_clock`; an operation concurrent
    /// with `clock` is not covered. Every recorded operation is one tick of
    /// its source, so for an observer whose state is the log up to `clock`,
    /// these are exactly the operations after it, in log order.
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
    /// prevents both against the snapshot current at append time. A
    /// snapshot saved after it must cover a prefix of the log
    /// ([`save_snapshot`](GeometricStore::save_snapshot)), which keeps the
    /// replay of the pending operations on the base they follow in the
    /// log; it can still be one that does not reach an operation's
    /// `from_clock` when that operation was recorded against a snapshot no
    /// longer held — the log then says so here.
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
    /// operation's `to_clock`; each operation gets [`step`]'s rule. `None`
    /// without a snapshot.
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
            step(&mut state, &mut clock, &op.delta)?;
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
    fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock) -> Result<(), DeltaApplyError> {
        // A prefix: once an operation is not covered, none after it is.
        let mut uncovered = false;
        for op in &self.operations {
            if is_covered(&op.delta.to_clock, clock) {
                if uncovered {
                    return Err(DeltaApplyError::SnapshotNotPrefix);
                }
            } else {
                uncovered = true;
            }
        }
        let snapshot = Snapshot {
            state: state.clone(),
            clock: clock.clone(),
            id: self.next_snapshot_id,
            timestamp: current_timestamp_ms(),
        };
        self.next_snapshot_id += 1;
        self.snapshots.push(snapshot);
        self.prune_snapshots();
        Ok(())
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
        // refusal leaves the store exactly as it was. A delta that is not
        // one tick of its source has no place in the log's causal order;
        // one whose tick the log already covers was applied, or reuses a
        // tick; one whose predecessor is not in the log is inapplicable.
        let Some((mut next, clock)) = self.replayed()? else {
            return Err(DeltaApplyError::NoState);
        };
        if !is_one_tick(&delta) {
            return Err(DeltaApplyError::NotOneTick);
        }
        if is_covered(&delta.to_clock, &clock) {
            return Err(DeltaApplyError::DuplicateOperation);
        }
        if !delta.from_clock.at_or_before(&clock) {
            return Err(DeltaApplyError::MissingPrerequisite);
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
        self.save_snapshot(&state, &clock).ok()?;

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
/// order, under the clock of the state each is applied to: one that is not
/// a single tick of its source is refused, one the clock covers is skipped,
/// one whose `from_clock` the clock does not reach is refused, any other is
/// applied and advances the clock. The same rule
/// [`MemoryStore`] replays by.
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
        if step(&mut state, &mut clock, &op.delta)? {
            ops_count += 1;
        }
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

        store.save_snapshot(&state, &clock).unwrap();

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
        store.save_snapshot(&state, &clock).unwrap();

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
        store.save_snapshot(&state, &clock).unwrap();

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
                ticked(node_id, 1),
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
        store.save_snapshot(&state, &clock).unwrap();

        // Add operations until auto-compact triggers — each computed on
        // the state the one before it left
        for i in 1..=5_u32 {
            clock.tick(node_id);
            store
                .append_operation(StateDelta::additive(
                    GA3::scalar(f64::from(i)),
                    ticked(node_id, u64::from(i - 1)),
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
        store.save_snapshot(&state, &clock).unwrap();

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

        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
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
            store
                .save_snapshot(&GA3::scalar(f64::from(i)), &VectorClock::new())
                .unwrap();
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
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(4.0),
                VectorClock::new(),
                ticked(node, 1),
                node,
            ))
            .expect("additive deltas are applicable");
        let state_before = store
            .get_current_state()
            .expect("the recorded log replays")
            .unwrap();
        let ops_before = store.operations_since_sequence(0).len();
        let snapshots_before = store.stats().snapshot_count;

        let refused =
            StateDelta::compressed(GA3::scalar(710.0), ticked(node, 1), ticked(node, 2), node);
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
            store
                .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
                .unwrap();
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
        store
            .save_snapshot(&GA3::scalar(1.0), &ticked(a, 1))
            .unwrap();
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
        store
            .save_snapshot(&GA3::scalar(0.0), &VectorClock::new())
            .unwrap();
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
        store
            .save_snapshot(&GA3::scalar(0.0), &ticked(a, 1))
            .unwrap();
        store
            .append_operation(plus_one(ticked(a, 1), ticked(a, 1).merge(&ticked(b, 1)), b))
            .expect("applicable against the snapshot current now");
        store
            .save_snapshot(&GA3::scalar(0.0), &VectorClock::new())
            .unwrap();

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

    // An operation without a tick is refused, not applied. Nothing can
    // ever cover it, so it would replay once per snapshot: round 3 applied
    // it, and round 4 (R4.3) replayed it `2`, saved that recovery as the
    // snapshot, and replayed `3`. An operation is one tick of its source.
    #[test]
    fn an_operation_without_a_tick_is_refused() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(0.0), &ticked(a, 1))
            .unwrap();
        assert_eq!(
            store.append_operation(plus_one(VectorClock::new(), VectorClock::new(), a)),
            Err(DeltaApplyError::NotOneTick)
        );
        assert_eq!(store.stats().operation_count, 0);
        assert_eq!(scalar(store.get_current_state()), Some(0.0));
    }

    // An operation the log's clock already covers was applied, or reuses a
    // tick: either way it is refused, and not applied twice. (Author's
    // finding, round 3: before a compaction it was applied a second time,
    // after one it was acknowledged and ignored.)
    #[test]
    fn an_operation_the_log_already_covers_is_refused() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(0.0), &VectorClock::new())
            .unwrap();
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
        seeded
            .save_snapshot(&GA3::scalar(1.0), &ticked(a, 1))
            .unwrap();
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
        store
            .save_snapshot(&GA3::scalar(10.0), &VectorClock::new())
            .unwrap();
        let plus_one = |n: u64| {
            StateDelta::additive(GA3::scalar(1.0), ticked(node, n - 1), ticked(node, n), node)
        };
        store.append_operation(plus_one(1)).expect("applicable");
        // A second snapshot arrives with a clock the pending operation is
        // NOT after: the replay is `10 + 1 = 11` either way.
        store
            .save_snapshot(&GA3::scalar(5.0), &VectorClock::new())
            .unwrap();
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

        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(StateDelta::additive(
                GA3::scalar(1.0),
                VectorClock::new(),
                ticked(node, 1),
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
        store.save_snapshot(&state, &clock).unwrap();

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

    fn padded(mut clock: VectorClock, node: Uuid) -> VectorClock {
        clock.clocks.entry(node).or_insert(0);
        clock
    }

    // A zero entry is not a tick. A redelivered operation whose clock
    // carries one is the same operation; an empty prerequisite that carries
    // one is still empty. (Round 4, R4.1: `{}→{a:1}` redelivered as
    // `{}→{a:1, b:0}` was accepted — recovery gave `3`, and `4` once that
    // recovery was saved as the snapshot — while `+1: {b:0}→{a:1}` was
    // refused as missing a prerequisite.)
    #[test]
    fn zero_entries_do_not_change_what_is_covered_or_reached() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .expect("applicable");
        assert_eq!(
            store.append_operation(plus_one(VectorClock::new(), padded(ticked(a, 1), b), a)),
            Err(DeltaApplyError::DuplicateOperation)
        );
        assert_eq!(scalar(store.get_current_state()), Some(2.0));

        // The snapshot round trip the finding ended with.
        let recovered = recover_state(&store).expect("replays").unwrap();
        assert_eq!(recovered.state.scalar_part(), 2.0);
        store
            .save_snapshot(&recovered.state, &recovered.clock)
            .expect("a recovered state is a prefix snapshot");
        assert_eq!(
            recover_state(&store)
                .expect("replays")
                .unwrap()
                .state
                .scalar_part(),
            2.0
        );

        let mut seeded = MemoryStore::new();
        seeded
            .save_snapshot(&GA3::scalar(0.0), &ticked(a, 1))
            .unwrap();
        seeded
            .append_operation(plus_one(
                padded(ticked(a, 1), b),
                ticked(a, 1).merge(&ticked(b, 1)),
                b,
            ))
            .expect("an empty prerequisite padded with a zero is empty");
        assert_eq!(scalar(seeded.get_current_state()), Some(1.0));
        // Nor does one on the state's side: a snapshot at `{b:0}` holds no
        // tick, so it does not reach `{a:1}`.
        let mut padded_state = MemoryStore::new();
        padded_state
            .save_snapshot(&GA3::scalar(0.0), &padded(VectorClock::new(), b))
            .unwrap();
        assert_eq!(
            padded_state.append_operation(plus_one(ticked(a, 1), ticked(a, 2), a)),
            Err(DeltaApplyError::MissingPrerequisite),
            "a zero entry does not reach a real tick"
        );
    }

    // An operation is one tick of its source: `to_clock` is `from_clock`
    // with the source's count up by one. A delta that claims more claims
    // ticks it cannot vouch for, and one that follows is then hidden as a
    // duplicate. (Round 4, R4.2: `+3: {}→{a:2}` arrived first and was
    // accepted; `+5: {}→{a:1}` then came back `DuplicateOperation` — state
    // `13` where test order gives `18`. An operation by A ending at
    // `{a:1, b:1}` could likewise hide an unseen B operation.) A delta that
    // claims no tick is refused for the mirror reason: nothing can ever
    // cover it. (Round 4, R4.3: `+1: {}→{}` replayed `2`, and `3` once the
    // recovery was saved as the snapshot and replayed again.)
    #[test]
    fn an_operation_is_one_tick_of_its_source() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(10.0), &VectorClock::new())
            .unwrap();
        let plus = |n: f64, from: VectorClock, to: VectorClock, node: Uuid| {
            StateDelta::additive(GA3::scalar(n), from, to, node)
        };

        for malformed in [
            plus(3.0, VectorClock::new(), ticked(a, 2), a), // a jump
            plus(1.0, VectorClock::new(), VectorClock::new(), a), // no tick
            plus(
                1.0,
                VectorClock::new(),
                ticked(a, 1).merge(&ticked(b, 1)),
                a,
            ), // another node's tick
            plus(1.0, ticked(a, 2), ticked(a, 3).merge(&ticked(b, 1)), a), // ditto, later
            plus(1.0, ticked(a, 1), ticked(a, 2), b), // the source's count moves, but by another's name
            plus(1.0, ticked(a, 1).merge(&ticked(b, 1)), ticked(a, 2), a), // drops b's tick
        ] {
            assert_eq!(
                store.append_operation(malformed),
                Err(DeltaApplyError::NotOneTick)
            );
        }
        assert_eq!(store.stats().operation_count, 0);
        assert_eq!(scalar(store.get_current_state()), Some(10.0));

        store
            .append_operation(plus(5.0, VectorClock::new(), ticked(a, 1), a))
            .expect("one tick");
        assert_eq!(scalar(store.get_current_state()), Some(15.0));
        store
            .append_operation(plus(3.0, ticked(a, 1), ticked(a, 2), a))
            .expect("the next tick");
        assert_eq!(scalar(store.get_current_state()), Some(18.0));
        assert_eq!(store.get_current_state().map(|_| ()), Ok(()));

        // A log that holds such a delta does not replay.
        let mut broken = MemoryStore::new();
        broken
            .save_snapshot(&GA3::scalar(10.0), &VectorClock::new())
            .unwrap();
        broken.operations.push_back(StoredOperation {
            delta: plus(3.0, VectorClock::new(), ticked(a, 2), a),
            sequence: 0,
            compacted: false,
        });
        assert_eq!(
            broken.get_current_state().map(|_| ()),
            Err(DeltaApplyError::NotOneTick)
        );
        assert!(broken.compact().is_none());
    }

    // Saving the recovered state is a no-op, and so is compaction: the
    // state according to the log does not depend on where along it a
    // snapshot was taken. (Round 4, R4.3's request, on the clocked
    // operation the unclocked one could not be.)
    #[test]
    fn saving_the_recovered_state_changes_nothing() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .unwrap();
        store
            .append_operation(plus_one(ticked(a, 1), ticked(a, 1).merge(&ticked(b, 1)), b))
            .unwrap();
        let before = recover_state(&store).unwrap().unwrap();
        assert_eq!(before.state.scalar_part(), 3.0);

        for _ in 0..3 {
            let recovered = recover_state(&store).unwrap().unwrap();
            store
                .save_snapshot(&recovered.state, &recovered.clock)
                .unwrap();
            let after = recover_state(&store).unwrap().unwrap();
            assert_eq!(after.state.scalar_part(), 3.0);
            assert_eq!(after.clock, before.clock);
        }
        store.compact().unwrap();
        let after = recover_state(&store).unwrap().unwrap();
        assert_eq!(after.state.scalar_part(), 3.0);
        assert_eq!(after.clock, before.clock);
    }

    // A snapshot must cover a prefix of the log. One that covers an
    // operation past an uncovered one replays that operation onto a base
    // it was not computed on — a rescale and an addition do not commute.
    // (Round 4, R4.4: over the log `[×1e-6 by A, +1 by B]` — state
    // `1.000001` — the valid B-only snapshot `2 @ {B:1}` recovered
    // `0.0000020000000000000008` at the same clock, with nothing pending
    // for the old one.)
    #[test]
    fn a_snapshot_that_does_not_cover_a_prefix_of_the_log_is_refused() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::with_config(MemoryStoreConfig {
            auto_compact: false,
            ..MemoryStoreConfig::default()
        });
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(
                StateDelta::between(
                    &GA3::scalar(1.0),
                    &GA3::scalar(1e-6),
                    VectorClock::new(),
                    ticked(a, 1),
                    a,
                )
                .unwrap(),
            )
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(b, 1), b))
            .unwrap();
        assert_eq!(scalar(store.get_current_state()), Some(1.000_001));
        let snapshots = store.stats().snapshot_count;

        assert_eq!(
            store.save_snapshot(&GA3::scalar(2.0), &ticked(b, 1)),
            Err(DeltaApplyError::SnapshotNotPrefix)
        );
        assert_eq!(store.stats().snapshot_count, snapshots);
        assert_eq!(scalar(store.get_current_state()), Some(1.000_001));
        assert_eq!(
            recover_state(&store).unwrap().unwrap().clock,
            ticked(a, 1).merge(&ticked(b, 1))
        );

        // Prefixes are accepted: nothing, the first operation, both.
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .save_snapshot(&GA3::scalar(1e-6), &ticked(a, 1))
            .unwrap();
        let recovered = recover_state(&store).unwrap().unwrap();
        store
            .save_snapshot(&recovered.state, &recovered.clock)
            .unwrap();
        assert_eq!(scalar(store.get_current_state()), Some(1.000_001));
    }

    // The log's invariants, on random sequences of everything a caller can
    // do: appends that are one tick of their source, computed on the state
    // of the moment or on an ancestor of it; redeliveries; jumps; deltas
    // without a tick; operations ahead of their predecessor; snapshots at
    // any prefix of the log — whose state is whatever the saver says — and
    // ones that are not prefixes; compactions. After every step the state
    // according to the log is the model's, a refusal changed nothing, and
    // neither did a snapshot or a compaction. (Rounds 2–4 each found a
    // defect of this kind that the pins of the round before did not; with
    // the one-tick rule, the prefix rule or the by-value clock comparison
    // removed, this fails.) Zero entries are sprinkled into the clocks:
    // no decision may depend on them.
    #[test]
    fn the_log_keeps_its_invariants_under_random_use() {
        for run in 0..300_u64 {
            let mut rng = Rng(0x3664 ^ run.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut store = MemoryStore::with_config(MemoryStoreConfig {
                auto_compact: false,
                // No pruning, so that every snapshot taken is counted.
                max_snapshots: usize::MAX,
                ..MemoryStoreConfig::default()
            });
            let mut log = Log::new(&mut store);

            for step in 0..60 {
                let before = Observation::of(&store);
                let deltas_before = log.deltas.len();
                log.compacted = false;
                let bits = rng.next();
                let outcome = match bits % 10 {
                    0..=7 => log.random_append(&mut store, &mut rng, bits),
                    8 => log.save_a_prefix(&mut store, &mut rng),
                    _ => log.save_a_non_prefix_or_compact(&mut store),
                };
                log.expect_outcome(bits, outcome, step);
                let after = Observation::of(&store);
                if log.deltas.len() == deltas_before {
                    after.nothing_appended(&before, step, log.compacted);
                }
                after.snapshot_count_as_expected(&before, (bits % 10) as usize, log.compacted);
                after.agrees_with_the_model(&log, step);
            }
            // Compaction and a snapshot of the recovery change nothing.
            let state = store.get_current_state().unwrap().unwrap();
            store.compact().unwrap();
            assert_eq!(store.get_current_state().unwrap(), Some(state.clone()));
            let recovered = recover_state(&store).unwrap().unwrap();
            store
                .save_snapshot(&recovered.state, &recovered.clock)
                .unwrap();
            assert_eq!(recover_state(&store).unwrap().unwrap().state, state);
        }
    }

    /// xorshift64* — small, deterministic, good enough for one test.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// The model: the state and the clock after each prefix of the log the
    /// store still holds, and the deltas accepted — in log order.
    struct Log {
        states: Vec<GA3>,
        clocks: Vec<VectorClock>,
        deltas: Vec<StateDelta>,
        nodes: [Uuid; 3],
        /// Whether the last step compacted — the one non-append that may
        /// empty the log.
        compacted: bool,
        /// What a concurrent append (step 4) must have returned, decided
        /// when it was attempted.
        expected_concurrent: Option<Result<(), DeltaApplyError>>,
    }

    impl Log {
        fn new(store: &mut MemoryStore) -> Self {
            store
                .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
                .unwrap();
            Self {
                states: vec![GA3::scalar(1.0)],
                clocks: vec![VectorClock::new()],
                deltas: Vec::new(),
                nodes: [Uuid::nil(), Uuid::from_u128(1), Uuid::from_u128(2)],
                compacted: false,
                expected_concurrent: None,
            }
        }

        fn current(&self) -> (&GA3, &VectorClock) {
            (self.states.last().unwrap(), self.clocks.last().unwrap())
        }

        fn push(&mut self, state: GA3, clock: VectorClock, delta: StateDelta) {
            self.states.push(state);
            self.clocks.push(clock);
            self.deltas.push(delta);
        }

        /// `clock`, with a zero entry for a random other node half the time.
        fn padded(&self, mut clock: VectorClock, rng: &mut Rng) -> VectorClock {
            if rng.below(2) == 0 {
                let other = self.nodes[rng.below(3) as usize];
                clock.clocks.entry(other).or_insert(0);
            }
            clock
        }

        /// The first eight kinds of append: one tick of a random node,
        /// computed on the current state (four times in ten) or on an
        /// ancestor of it the node has not moved past; a redelivery of an
        /// accepted delta; a jump of two ticks; no tick at all.
        fn random_append(
            &mut self,
            store: &mut MemoryStore,
            rng: &mut Rng,
            bits: u64,
        ) -> Result<(), DeltaApplyError> {
            let node = self.nodes[rng.below(3) as usize];
            let mut ticks = VectorClock::new();
            ticks.tick(node);
            let (state, clock) = self.current();
            let (state, clock) = (state.clone(), clock.clone());
            match bits % 10 {
                0..=3 => {
                    let n = 1.0 + f64::from(u32::try_from(bits / 10 % 3).unwrap());
                    let from = self.padded(clock.clone(), rng);
                    let to = self.padded(clock.merge(&ticks), rng);
                    let delta = StateDelta::additive(GA3::scalar(n), from, to.clone(), node);
                    let outcome = store.append_operation(delta.clone());
                    if outcome.is_ok() {
                        self.push(
                            GA3::scalar(state.scalar_part() + n),
                            clock.merge(&to),
                            delta,
                        );
                    }
                    outcome
                }
                4 => {
                    let k = rng.below(self.states.len() as u64) as usize;
                    let from = self.clocks[k].clone();
                    let mut to = from.clone();
                    to.tick(node);
                    // Accepted unless the log already covers that tick.
                    let covered = to.at_or_before(&clock);
                    let delta = StateDelta::additive(GA3::scalar(1.0), from, to.clone(), node);
                    self.expected_concurrent = Some(if covered {
                        Err(DeltaApplyError::DuplicateOperation)
                    } else {
                        Ok(())
                    });
                    let outcome = store.append_operation(delta.clone());
                    if outcome.is_ok() {
                        self.push(
                            GA3::scalar(state.scalar_part() + 1.0),
                            clock.merge(&to),
                            delta,
                        );
                    }
                    outcome
                }
                5 if !self.deltas.is_empty() => {
                    let delta = self.deltas[rng.below(self.deltas.len() as u64) as usize].clone();
                    store.append_operation(delta)
                }
                6 => {
                    // Two past the current count of `node`.
                    let mut to = clock.clone();
                    to.tick(node);
                    to.tick(node);
                    store.append_operation(StateDelta::additive(GA3::scalar(1.0), clock, to, node))
                }
                _ => store.append_operation(StateDelta::additive(
                    GA3::scalar(1.0),
                    clock.clone(),
                    clock,
                    node,
                )),
            }
        }

        /// A snapshot at a prefix of the log — its state, its clock.
        fn save_a_prefix(
            &self,
            store: &mut MemoryStore,
            rng: &mut Rng,
        ) -> Result<(), DeltaApplyError> {
            let k = rng.below(self.states.len() as u64) as usize;
            store.save_snapshot(&self.states[k], &self.clocks[k])
        }

        /// A snapshot whose clock covers an operation past one it does not
        /// cover, when the log has one; compaction otherwise. After a
        /// compaction the store no longer holds the operations, so the
        /// earlier prefixes are no longer the log's.
        fn save_a_non_prefix_or_compact(
            &mut self,
            store: &mut MemoryStore,
        ) -> Result<(), DeltaApplyError> {
            self.compacted = false;
            // `deltas[j]`'s clock covers `deltas[j]` and not `deltas[i]`.
            let non_prefix = (0..self.deltas.len()).find_map(|i| {
                (i + 1..self.deltas.len()).find_map(|j| {
                    (!self.deltas[i]
                        .to_clock
                        .at_or_before(&self.deltas[j].to_clock))
                    .then_some(self.deltas[j].to_clock.clone())
                })
            });
            if let Some(covering) = non_prefix {
                store.save_snapshot(self.states.last().unwrap(), &covering)
            } else {
                store.compact();
                self.compacted = true;
                self.states = vec![self.states.pop().unwrap()];
                self.clocks = vec![self.clocks.pop().unwrap()];
                self.deltas.clear();
                Ok(())
            }
        }

        /// What each kind of step must have returned.
        fn expect_outcome(&mut self, bits: u64, outcome: Result<(), DeltaApplyError>, step: usize) {
            match bits % 10 {
                4 => assert_eq!(
                    Some(outcome),
                    self.expected_concurrent.take(),
                    "step {step}: concurrent append"
                ),
                5 if !self.deltas.is_empty() => {
                    assert_eq!(
                        outcome,
                        Err(DeltaApplyError::DuplicateOperation),
                        "step {step}"
                    );
                }
                6 | 7 => assert_eq!(outcome, Err(DeltaApplyError::NotOneTick), "step {step}"),
                8 => assert_eq!(outcome, Ok(()), "step {step}: prefix snapshot"),
                9 if !self.compacted => assert_eq!(
                    outcome,
                    Err(DeltaApplyError::SnapshotNotPrefix),
                    "step {step}"
                ),
                _ => {}
            }
        }
    }

    /// The store as seen from outside, before and after a step.
    struct Observation {
        state: Result<Option<GA3>, DeltaApplyError>,
        recovery: Result<Option<(GA3, VectorClock)>, DeltaApplyError>,
        operations: usize,
        snapshots: usize,
    }

    impl Observation {
        fn of(store: &MemoryStore) -> Self {
            Self {
                state: store.get_current_state(),
                recovery: recover_state(store).map(|r| r.map(|r| (r.state, r.clock))),
                operations: store.stats().operation_count,
                snapshots: store.stats().snapshot_count,
            }
        }

        fn same_recovery(a: &Self, b: &Self) -> bool {
            match (&a.recovery, &b.recovery) {
                (Ok(None), Ok(None)) => true,
                (Ok(Some((s1, c1))), Ok(Some((s2, c2)))) => s1 == s2 && c1.same_ticks(c2),
                _ => false,
            }
        }

        /// Nothing was appended: the state and the recovery are as they
        /// were, and so is the log — unless the step compacted it.
        fn nothing_appended(&self, before: &Self, step: usize, compacted: bool) {
            assert_eq!(self.state, before.state, "step {step}: state");
            assert!(Self::same_recovery(self, before), "step {step}: recovery");
            if !compacted {
                assert_eq!(
                    self.operations, before.operations,
                    "step {step}: operations"
                );
            }
        }

        /// Exactly the accepted snapshots were taken: a prefix snapshot
        /// (step 8) and a compaction add one; a refused one adds none.
        fn snapshot_count_as_expected(&self, before: &Self, kind: usize, compacted: bool) {
            let added = usize::from(kind == 8 || compacted);
            assert_eq!(
                self.snapshots,
                before.snapshots + added,
                "snapshot count (kind {kind}, compacted {compacted})"
            );
        }

        /// The state and the clock according to the log are the model's,
        /// through both replay paths.
        fn agrees_with_the_model(&self, log: &Log, step: usize) {
            let (state, clock) = log.current();
            assert_eq!(
                self.state.as_ref().unwrap().as_ref().map(GA3::scalar_part),
                Some(state.scalar_part()),
                "step {step}"
            );
            let recovered = self.recovery.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(
                recovered.0.scalar_part(),
                state.scalar_part(),
                "step {step}"
            );
            assert!(
                recovered.1.same_ticks(clock),
                "step {step}: clock {:?} vs {:?}",
                recovered.1,
                clock
            );
        }
    }

    #[test]
    fn test_operations_since_sequence() {
        let mut store = MemoryStore::new();
        let node_id = Uuid::new_v4();

        store
            .save_snapshot(&GA3::scalar(0.0), &VectorClock::new())
            .unwrap();

        let mut clock = VectorClock::new();
        for _ in 0..5 {
            let from = clock.clone();
            clock.tick(node_id);
            store
                .append_operation(StateDelta::additive(
                    GA3::scalar(1.0),
                    from,
                    clock.clone(),
                    node_id,
                ))
                .expect("additive deltas are applicable");
        }

        let ops = store.operations_since_sequence(3);
        assert_eq!(ops.len(), 2); // sequences 3 and 4
    }
}
