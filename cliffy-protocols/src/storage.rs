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
//!   taken, and saving the recovered state, or compacting, changes nothing.
//! - **A snapshot is a checkpoint.** [`GeometricStore::save_snapshot`]
//!   accepts a state and a clock only when the store's own log has them:
//!   on an empty store, any state of eight finite coefficients — that is the
//!   seed, and nothing can be appended before it; afterwards, exactly a
//!   prefix of the history the store holds, the latest snapshot followed by
//!   the recorded operations. The seed re-saved, the recovered state, a
//!   checkpoint of it. Not a copy of the seed from before a compaction, not
//!   a clock naming a tick only a pending operation brings, not the right
//!   clock with another value: nothing is saved then
//!   ([`DeltaApplyError::SnapshotNotPrefix`]). So an acknowledged operation
//!   stays acknowledged, whatever snapshots are saved and wherever the log
//!   is compacted — and there is no trusted value here, the store verifies
//!   what it is given. A peer's snapshot is not a checkpoint of this store;
//!   to start from one, start from an empty store.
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

use crate::delta::{all_finite, DeltaApplyError, StateDelta};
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
/// count equal. Only this shape can take part in the log's causal order:
/// a clock that covers `to_clock` then holds the source's tick the
/// operation claimed. What the clock cannot know is *which payload* claimed
/// it — that is the log's, by order — so a source that ticks twice for one
/// operation, or reuses a tick, makes two operations indistinguishable to
/// coverage; unique ticks per source are the caller's part of the contract.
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
    /// Timestamp when the snapshot was taken: milliseconds since the
    /// epoch, by the clock the store was configured with
    /// ([`MemoryStoreConfig::now_ms`]) — `0` where there is none, as on
    /// `wasm32-unknown-unknown` by default.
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
    /// Save a state snapshot — a checkpoint of this store's log.
    ///
    /// The snapshot becomes the base every recorded operation replays
    /// onto, and the store takes it only when its own log has it. On an
    /// empty store, any state of eight finite coefficients is accepted:
    /// that is the seed, the first thing a store needs. Afterwards the
    /// pair is accepted exactly when the log — the latest snapshot, then
    /// each recorded operation in turn — has that state at that clock
    /// after some prefix of the history the store holds. The seed
    /// re-saved, the recovered state, a checkpoint of it. Nothing else:
    /// there is no trusted value, the store reproduces what it is given or
    /// refuses it. A snapshot from another peer is not a checkpoint of this
    /// store; to start from one, start from an empty store (`clear`, or a
    /// new one) — replacing a live store's history is not an operation.
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::SnapshotNotFinite`] when the state has a
    /// coefficient that is not finite. [`DeltaApplyError::SnapshotNotPrefix`]
    /// when the log does not have the pair at any prefix it holds. Nothing
    /// is saved in either case.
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
    /// that claims several ticks, or another node's) — decided before the
    /// log is replayed; then, should the store's own retained log fail to
    /// replay, that error — which the two rules above keep from happening
    /// through these methods; [`DeltaApplyError::DuplicateOperation`] when
    /// the replayed state's clock already covers `delta.to_clock`;
    /// [`DeltaApplyError::MissingPrerequisite`] when it does not reach
    /// `delta.from_clock`; otherwise the [`DeltaApplyError`] that applying
    /// `delta` to the replayed state raises. A tick reused with a dependency
    /// the log has not seen is the latter, not a duplicate: the clock does
    /// not cover `to_clock` then.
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
    /// Maximum number of snapshots to keep. The latest is always one of
    /// them — it is the base the log replays onto — so `0` keeps one.
    pub max_snapshots: usize,
    /// Maximum operations before auto-compact
    pub max_operations_before_compact: usize,
    /// Whether to auto-compact
    pub auto_compact: bool,
    /// The wall clock snapshots are stamped with, in milliseconds since
    /// the epoch ([`Snapshot::timestamp`]).
    ///
    /// The default reads the system clock where there is one. On
    /// `wasm32-unknown-unknown` there is none — `SystemTime::now` panics
    /// there — so the default reads `0`, and [`Snapshot::id`] orders
    /// snapshots. A build that has a clock supplies it:
    /// `MemoryStoreConfig { now_ms: || js_sys::Date::now() as u64, ..
    /// Default::default() }` in a browser. (Review round 5, R5.4: seeding a
    /// store — the one thing it needs before any other — panicked in every
    /// browser.)
    pub now_ms: fn() -> u64,
}

impl Default for MemoryStoreConfig {
    fn default() -> Self {
        Self {
            max_snapshots: 10,
            max_operations_before_compact: 1000,
            auto_compact: true,
            now_ms: system_time_ms,
        }
    }
}

/// The system clock in milliseconds since the epoch, where there is one.
#[cfg(not(target_arch = "wasm32"))]
fn system_time_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// No system clock on `wasm32-unknown-unknown`: `SystemTime::now` panics
/// there. The store's configuration carries the clock a build has.
#[cfg(target_arch = "wasm32")]
fn system_time_ms() -> u64 {
    0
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
    /// prevents both against the log current at append time, and
    /// [`save_snapshot`](GeometricStore::save_snapshot) takes only a
    /// snapshot the log itself produces, so no snapshot can take a
    /// prerequisite away from a pending operation.
    ///
    /// # Errors
    /// The [`DeltaApplyError`] raised by the first recorded delta that is
    /// refused. Through the store's own methods this does not happen:
    /// [`append_operation`](GeometricStore::append_operation) checks each
    /// delta against the log it is recorded into, and
    /// [`save_snapshot`](GeometricStore::save_snapshot) takes only a
    /// snapshot the log already produces. `Err` means the retained log was
    /// damaged by other means.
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

    /// Prune old snapshots beyond `max_snapshots`. The latest is the base
    /// the log replays onto: it stays, whatever `max_snapshots` says.
    fn prune_snapshots(&mut self) {
        while self.snapshots.len() > self.config.max_snapshots.max(1) {
            self.snapshots.remove(0);
        }
    }

    /// Check if compaction is needed.
    fn should_compact(&self) -> bool {
        self.config.auto_compact
            && self.operations.len() >= self.config.max_operations_before_compact
    }

    /// The state and its clock at each prefix of the history the store
    /// holds — the latest snapshot, then the recorded operations in turn.
    ///
    /// `Ok(true)` when `(state, clock)` is one of them; the error of the
    /// first recorded operation that does not replay. An empty store holds
    /// no history, so on one every pair is a prefix: the seed.
    fn is_checkpoint(&self, state: &GA3, clock: &VectorClock) -> Result<bool, DeltaApplyError> {
        let Some(base) = self.snapshots.last() else {
            return Ok(self.operations.is_empty());
        };
        let mut current = base.state.clone();
        let mut current_clock = base.clock.clone();
        for op in std::iter::once(None).chain(self.operations.iter().map(Some)) {
            if let Some(op) = op {
                step(&mut current, &mut current_clock, &op.delta)?;
            }
            if current == *state && current_clock == *clock {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl GeometricStore for MemoryStore {
    fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock) -> Result<(), DeltaApplyError> {
        // Verified, not trusted: the store reproduces the pair from its own
        // log or refuses it. Nothing is saved otherwise.
        if !all_finite(state) {
            return Err(DeltaApplyError::SnapshotNotFinite);
        }
        if !self.is_checkpoint(state, clock)? {
            return Err(DeltaApplyError::SnapshotNotPrefix);
        }
        let snapshot = Snapshot {
            state: state.clone(),
            clock: clock.clone(),
            id: self.next_snapshot_id,
            timestamp: (self.config.now_ms)(),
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
        // Validated against the state and clock the log will apply it to —
        // replayed, not cached — and before anything is recorded, so a
        // refusal leaves the store exactly as it was. The shape first,
        // before the log is replayed: a delta that is not one tick of its
        // source has no place in the log's causal order whatever the log
        // holds. Then `step`'s rule on the replayed state — the same one
        // replay goes by: one whose tick the log already covers was
        // applied, or reuses a tick; one whose predecessor is not in the
        // log is inapplicable.
        if self.snapshots.is_empty() {
            return Err(DeltaApplyError::NoState);
        }
        if !is_one_tick(&delta) {
            return Err(DeltaApplyError::NotOneTick);
        }
        let Some((mut next, mut clock)) = self.replayed()? else {
            return Err(DeltaApplyError::NoState);
        };
        if !step(&mut next, &mut clock, &delta)? {
            return Err(DeltaApplyError::DuplicateOperation);
        }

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
            ..MemoryStoreConfig::default()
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
            auto_compact: false,
            ..MemoryStoreConfig::default()
        };
        let mut store = MemoryStore::with_config(config);
        let node = Uuid::new_v4();
        store
            .save_snapshot(&GA3::scalar(0.0), &VectorClock::new())
            .unwrap();

        // Checkpoint after each of five operations: more snapshots than
        // `max`. (Until round 5 this saved five unrelated states at one
        // clock — a replacement of the base, which the store no longer
        // takes.)
        for n in 1..=5 {
            let delta =
                StateDelta::additive(GA3::scalar(1.0), ticked(node, n - 1), ticked(node, n), node);
            store.append_operation(delta).unwrap();
            let recovered = recover_state(&store).unwrap().unwrap();
            store
                .save_snapshot(&recovered.state, &recovered.clock)
                .unwrap();
        }

        // Only the newest three are kept — the latest of them the base —
        // and no operation is dropped.
        assert_eq!(store.snapshots.len(), 3);
        assert_eq!(
            store.load_latest_snapshot().unwrap().state.scalar_part(),
            5.0
        );
        assert_eq!(store.stats().operation_count, 5);
    }

    // A snapshot's stamp is the configured clock's reading. The default is
    // the system clock where there is one, and `0` on
    // `wasm32-unknown-unknown`, where `SystemTime::now` panics — so that
    // seeding a store, which every other operation needs, is possible in a
    // browser (`cliffy-wasm/tests/wasm_store.rs`). (Review round 5, R5.4.)
    #[test]
    fn snapshots_are_stamped_by_the_configured_clock() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static MILLIS: AtomicU64 = AtomicU64::new(5_000);
        let config = MemoryStoreConfig {
            now_ms: || MILLIS.fetch_add(1, Ordering::SeqCst),
            ..MemoryStoreConfig::default()
        };
        let a = Uuid::nil();
        let mut store = MemoryStore::with_config(config);
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .unwrap();
        store.compact().unwrap();
        let stamps: Vec<u64> = [0, 1]
            .map(|id| store.load_snapshot(id).unwrap().timestamp)
            .to_vec();
        assert_eq!(stamps, [5_000, 5_001]);

        let default = MemoryStore::default();
        let clock = default.config.now_ms;
        if cfg!(target_arch = "wasm32") {
            assert_eq!(clock(), 0);
        } else {
            assert!(clock() > 1_600_000_000_000, "{}", clock());
        }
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

    // A snapshot that would take a pending operation's prerequisite away
    // is refused: `{}` is neither the base's clock nor the clock after the
    // operation, so the pair is not a prefix of the log. The log replays
    // as before. (Round 3, R3.21: accepted, and the log then failed to
    // replay. Round 5: a snapshot is something the store verifies, not
    // something it is told.)
    #[test]
    fn a_snapshot_that_removes_a_prerequisite_is_refused() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(0.0), &ticked(a, 1))
            .unwrap();
        store
            .append_operation(plus_one(ticked(a, 1), ticked(a, 1).merge(&ticked(b, 1)), b))
            .expect("applicable against the snapshot current now");
        assert_eq!(
            store.save_snapshot(&GA3::scalar(0.0), &VectorClock::new()),
            Err(DeltaApplyError::SnapshotNotPrefix)
        );

        assert_eq!(scalar(store.get_current_state()), Some(1.0));
        assert_eq!(
            recover_state(&store).unwrap().unwrap().operations_replayed,
            1
        );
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
        // The seed is saved again while the operation is pending — a valid
        // checkpoint, the log's first prefix. (Until round 5 this was a
        // snapshot of `5` at the same clock: a replacement the store no
        // longer takes.) A cached "current state" was reset to the
        // snapshot's own `10`, with the pending `+1` still in the log.
        store
            .save_snapshot(&GA3::scalar(10.0), &VectorClock::new())
            .unwrap();
        let replayed = store.get_current_state().expect("replays").unwrap();
        assert_eq!(replayed.scalar_part(), 11.0);

        store.append_operation(plus_one(2)).expect("applicable");
        let snapshot = store.compact().expect("there is a snapshot to replay from");
        assert_eq!(
            snapshot.state.scalar_part(),
            12.0,
            "10 + two pending operations"
        );
        assert_eq!(
            store
                .get_current_state()
                .expect("replays")
                .unwrap()
                .scalar_part(),
            12.0
        );
        let recovered = recover_state(&store).expect("replays").unwrap();
        assert_eq!(recovered.state.scalar_part(), 12.0);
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
        let after_first = recover_state(&store).unwrap().unwrap();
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

        // Prefixes are accepted: nothing, the first operation, both —
        // each with the state the log had there. `1e-6` is what the first
        // operation aimed at; the log has what it reconstructed.
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        assert_eq!(
            store.save_snapshot(&GA3::scalar(1e-6), &after_first.clock.clone()),
            Err(DeltaApplyError::SnapshotNotPrefix)
        );
        store
            .save_snapshot(&after_first.state, &after_first.clock)
            .unwrap();
        let recovered = recover_state(&store).unwrap().unwrap();
        store
            .save_snapshot(&recovered.state, &recovered.clock)
            .unwrap();
        assert_eq!(scalar(store.get_current_state()), Some(1.000_001));
    }

    // A checkpoint is a prefix of the history the store still holds, and
    // after a compaction that history starts at the frontier. A copy of
    // the seed held from before is then no longer a prefix: resaving it
    // rolled the state back to before an acknowledged operation, and let
    // its redelivery in. Acknowledged history does not depend on the
    // compaction threshold. (Round 5, R5.1: at thresholds 1 and 2 the
    // resave was `Ok` and recovered `1` where 6 was acknowledged; round
    // 4's B-only snapshot was accepted after a compaction too.)
    #[test]
    fn a_snapshot_from_before_the_compaction_frontier_is_refused() {
        let a = Uuid::nil();
        for threshold in [1, 2, 1000] {
            let mut store = MemoryStore::with_config(MemoryStoreConfig {
                max_operations_before_compact: threshold,
                ..MemoryStoreConfig::default()
            });
            store
                .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
                .unwrap();
            let held = store.load_latest_snapshot().unwrap();
            store
                .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
                .unwrap();
            assert_eq!(scalar(store.get_current_state()), Some(2.0));
            let compacted = store.stats().operation_count == 0;

            let resaved = store.save_snapshot(&held.state, &held.clock);
            // Before a compaction the seed is still the base.
            let expected = if compacted {
                Err(DeltaApplyError::SnapshotNotPrefix)
            } else {
                Ok(())
            };
            assert_eq!(resaved, expected, "threshold {threshold}");
            assert_eq!(
                scalar(store.get_current_state()),
                Some(2.0),
                "threshold {threshold}"
            );
            assert_eq!(
                store.append_operation(plus_one(VectorClock::new(), ticked(a, 1), a)),
                Err(DeltaApplyError::DuplicateOperation),
                "threshold {threshold}"
            );
        }

        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        for threshold in [1, 2, 3] {
            let mut store = MemoryStore::with_config(MemoryStoreConfig {
                max_operations_before_compact: threshold,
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
            assert_eq!(
                store.save_snapshot(&GA3::scalar(2.0), &ticked(b, 1)),
                Err(DeltaApplyError::SnapshotNotPrefix),
                "threshold {threshold}"
            );
            assert_eq!(
                scalar(store.get_current_state()),
                Some(1.000_001),
                "threshold {threshold}"
            );
        }
    }

    // A snapshot's clock is the clock of a prefix: it may not claim a tick
    // that only a pending operation brings. `{A:1}` over the log
    // `[+1 by B, +1 by A]` covers no operation, yet names A's tick; once B
    // ran, the clock would cover A's operation and skip it. (Round 5,
    // R5.2: accepted as covering zero operations — `2` pending, `1`
    // replayed, `2` recovered instead of `3`.)
    #[test]
    fn a_snapshot_may_not_claim_a_tick_a_pending_operation_brings() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(b, 1), b))
            .unwrap();
        store
            .append_operation(plus_one(ticked(b, 1), ticked(b, 1).merge(&ticked(a, 1)), a))
            .unwrap();
        assert_eq!(store.stats().pending_operations, 2);
        assert_eq!(
            store.save_snapshot(&GA3::scalar(1.0), &ticked(a, 1)),
            Err(DeltaApplyError::SnapshotNotPrefix)
        );
        let recovered = recover_state(&store).unwrap().unwrap();
        assert_eq!(recovered.state.scalar_part(), 3.0);
        assert_eq!(recovered.operations_replayed, 2);
        assert_eq!(recovered.clock, ticked(a, 1).merge(&ticked(b, 1)));
    }

    // A snapshot is accepted only when it is what the log has at a prefix:
    // the right clock with another value is not. (Round 5, R5.9: `999 @
    // {A:1,B:1}` was saved over the log ending `1.000001`, and recovered
    // `1000`.)
    #[test]
    fn a_snapshot_whose_value_is_not_the_log_s_is_refused() {
        let (a, b) = (Uuid::nil(), Uuid::from_u128(1));
        let mut store = MemoryStore::new();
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
        for clock in [
            ticked(a, 1),
            ticked(a, 1).merge(&ticked(b, 1)),
            VectorClock::new(),
        ] {
            assert_eq!(
                store.save_snapshot(&GA3::scalar(999.0), &clock.clone()),
                Err(DeltaApplyError::SnapshotNotPrefix),
                "clock {clock:?}"
            );
        }
        assert_eq!(scalar(store.get_current_state()), Some(1.000_001));
        assert_eq!(store.stats().snapshot_count, 1);
    }

    // A snapshot's state is eight finite coefficients or it is not a state:
    // a `NaN` scalar was saved, recovered, compacted, and serialized as
    // `null` — which does not read back. (Round 5, R5.9.)
    #[test]
    fn a_snapshot_with_a_non_finite_coefficient_is_refused() {
        let a = Uuid::nil();
        let mut store = MemoryStore::new();
        assert_eq!(
            store.save_snapshot(&GA3::scalar(f64::NAN), &VectorClock::new()),
            Err(DeltaApplyError::SnapshotNotFinite)
        );
        assert_eq!(store.stats().snapshot_count, 0);
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .unwrap();
        assert_eq!(
            store.save_snapshot(&GA3::scalar(f64::INFINITY), &ticked(a, 1)),
            Err(DeltaApplyError::SnapshotNotFinite)
        );
        assert_eq!(store.stats().snapshot_count, 1);
        let json = serde_json::to_string(&store.load_latest_snapshot().unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<Snapshot>(&json).unwrap().clock,
            VectorClock::new()
        );
    }

    // A successful seed is loadable, whatever the retention: pruning never
    // removes the latest snapshot. (Round 5, R5.3: with `max_snapshots:
    // 0` the seed was saved — `Ok` — and pruned at once: `None` recovered,
    // and a valid append refused with `NoState`.)
    #[test]
    fn pruning_never_removes_the_latest_snapshot() {
        let a = Uuid::nil();
        let mut store = MemoryStore::with_config(MemoryStoreConfig {
            max_snapshots: 0,
            ..MemoryStoreConfig::default()
        });
        store
            .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
            .unwrap();
        assert_eq!(store.stats().snapshot_count, 1);
        assert!(recover_state(&store).unwrap().is_some());
        store
            .append_operation(plus_one(VectorClock::new(), ticked(a, 1), a))
            .unwrap();
        store
            .save_snapshot(&GA3::scalar(2.0), &ticked(a, 1))
            .unwrap();
        assert_eq!(store.stats().snapshot_count, 1);
        assert_eq!(scalar(store.get_current_state()), Some(2.0));
    }

    // The log's invariants on random sequences of everything a caller can
    // do, against a model that predicts every outcome before the store is
    // called. The model is integer arithmetic on three fixed counts — it
    // uses no `VectorClock` — and holds the state and clock at every
    // prefix of the history the store still holds.
    //
    // Every kind of step is predicted and counted: an operation on the
    // current state; one on an ancestor of it; a tick reused with a
    // dependency the log has not seen; a tick ahead of its own; a
    // redelivery; a jump of two ticks; another node's tick; no tick; a
    // compaction; a snapshot at a prefix the store holds, at one the
    // latest has left behind, with another value at a prefix's clock,
    // naming a pending operation's tick without its prerequisite, with a
    // state that is not finite. A third of the sequences keep one
    // snapshot only. The
    // counts are asserted — a kind that never happened fails the test.
    // Zero entries are sprinkled into every clock: no decision may depend
    // on them. A third of the sequences auto-compact.
    //
    // After every step both recovery paths and `stats` agree with the
    // model. (Round 5, R5.10: the first such model predicted four of its
    // kinds by nothing. It ticked a clock with `merge`, which keeps the
    // larger count, so 6,521 of its 7,239 ordinary appends were refused
    // unnoticed; it never once offered a missing prerequisite; and the
    // mutants it was said to detect survived it.)
    #[test]
    fn the_log_keeps_its_invariants_under_random_use() {
        let mut counts = Counts::default();
        for seed in 1..=240_u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            // Retention 0 in a third of the sequences: the latest snapshot
            // is the base, and must stay.
            let retention = if seed % 3 == 2 { 0 } else { 3 };
            let mut store = MemoryStore::with_config(MemoryStoreConfig {
                max_snapshots: retention,
                max_operations_before_compact: 4,
                auto_compact: seed % 3 == 1,
                now_ms: system_time_ms,
            });
            let mut model = Model {
                auto_compact: seed % 3 == 1,
                retention,
                ..Model::default()
            };
            model.seed(&mut store, 9, &mut rng);
            for step in 0..128 {
                model.step(&mut store, &mut rng, &mut counts);
                model.agrees_with(&store, seed, step);
            }
            model.compact(&mut store, &mut counts);
            model.agrees_with(&store, seed, 128);
        }
        counts.assert_covered();
    }

    /// The steps the model generates.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Ordinary,
        NonFinite,
        Ancestor,
        ReusedUnseen,
        Ahead,
        Redelivery,
        Jump,
        CrossTick,
        Unticked,
        Checkpoint,
        Stale,
        WrongValue,
        PartialClaim,
    }

    const KINDS: usize = 13;

    impl Kind {
        const ALL: [Self; KINDS] = [
            Self::Ordinary,
            Self::NonFinite,
            Self::Ancestor,
            Self::ReusedUnseen,
            Self::Ahead,
            Self::Redelivery,
            Self::Jump,
            Self::CrossTick,
            Self::Unticked,
            Self::Checkpoint,
            Self::Stale,
            Self::WrongValue,
            Self::PartialClaim,
        ];

        fn index(self) -> usize {
            Self::ALL.iter().position(|k| *k == self).unwrap()
        }
    }

    /// How often each kind was accepted and refused. The expected outcome
    /// of each kind is known — only an ordinary operation, a checkpoint
    /// and a compaction are ever accepted — so the counts say whether the
    /// kind happened at all.
    #[derive(Debug, Default)]
    struct Counts {
        accepted: [usize; KINDS],
        refused: [usize; KINDS],
        compactions: usize,
    }

    impl Counts {
        fn tally(&mut self, kind: Kind, outcome: Result<(), DeltaApplyError>) {
            let index = kind.index();
            if outcome.is_ok() {
                self.accepted[index] += 1;
            } else {
                self.refused[index] += 1;
            }
        }

        /// Every kind happened, with its outcome, at least this often.
        fn assert_covered(&self) {
            const LEAST: usize = 100;
            for kind in Kind::ALL {
                let index = kind.index();
                let (accepted, refused) = (self.accepted[index], self.refused[index]);
                match kind {
                    Kind::Ordinary | Kind::Checkpoint => {
                        assert!(accepted >= LEAST, "{kind:?}: {accepted} accepted");
                        assert_eq!(refused, 0, "{kind:?}: {refused} refused");
                    }
                    // An ancestor of a node still at zero is the current
                    // tick, and is tallied as an ordinary operation. A
                    // stale prefix needs a compaction to have left one
                    // behind, a partial claim an operation with a
                    // dependency; otherwise the step is generated as the
                    // kind it falls back to.
                    Kind::Ancestor
                    | Kind::ReusedUnseen
                    | Kind::Ahead
                    | Kind::Redelivery
                    | Kind::Jump
                    | Kind::CrossTick
                    | Kind::Unticked
                    | Kind::NonFinite
                    | Kind::Stale
                    | Kind::WrongValue
                    | Kind::PartialClaim => {
                        assert!(refused >= LEAST, "{kind:?}: {refused} refused");
                        assert_eq!(accepted, 0, "{kind:?}: {accepted} accepted");
                    }
                }
            }
            assert!(
                self.compactions >= LEAST,
                "{} compactions",
                self.compactions
            );
        }
    }

    /// Three nodes' counts: the model's clock, compared and ticked as
    /// plain arithmetic.
    type Ticks = [u64; 3];

    fn node(index: usize) -> Uuid {
        Uuid::from_u128(index as u128)
    }

    fn le(a: Ticks, b: Ticks) -> bool {
        (0..3).all(|i| a[i] <= b[i])
    }

    fn next(mut ticks: Ticks, index: usize) -> Ticks {
        ticks[index] += 1;
        ticks
    }

    fn ticks_of(clock: &VectorClock) -> Ticks {
        std::array::from_fn(|i| clock.get(node(i)))
    }

    /// The clock with these counts, and a zero entry for every node whose
    /// padding bit is set — node 3 is in no model and only ever padded.
    fn clock_of(ticks: Ticks, pad: u64) -> VectorClock {
        let mut clock = VectorClock::new();
        for (i, &count) in ticks.iter().enumerate() {
            if count > 0 || pad & (1 << i) != 0 {
                clock.clocks.insert(node(i), count);
            }
        }
        if pad & (1 << 3) != 0 {
            clock.clocks.insert(node(3), 0);
        }
        clock
    }

    /// An operation the model offers the store: an integer added to the
    /// scalar, one tick of its source.
    #[derive(Clone, Copy, Debug)]
    struct Op {
        value: i64,
        source: usize,
        from: Ticks,
        to: Ticks,
    }

    impl Op {
        fn delta(&self, from_pad: u64, to_pad: u64) -> StateDelta {
            StateDelta::additive(
                GA3::scalar(self.value as f64),
                clock_of(self.from, from_pad),
                clock_of(self.to, to_pad),
                node(self.source),
            )
        }
    }

    /// The model: the base snapshot, the operations the store still holds,
    /// and the state and clock at every prefix of the history since the
    /// last compaction — `chain[latest]` is the base, and a snapshot is a
    /// checkpoint exactly when it is at `latest` or after it: what the
    /// store can reproduce from its latest snapshot. `ever` is every
    /// prefix there ever was: the ones before `latest` are what a stale
    /// snapshot claims.
    #[derive(Default)]
    struct Model {
        base: (i64, Ticks),
        ops: Vec<Op>,
        chain: Vec<(i64, Ticks)>,
        latest: usize,
        ever: Vec<(i64, Ticks)>,
        ever_ops: Vec<Op>,
        snapshots: usize,
        auto_compact: bool,
        /// `max_snapshots` — the store keeps the newest of them, and the
        /// latest.
        retention: usize,
    }

    impl Model {
        /// The prefixes a snapshot may claim.
        fn checkpoints(&self) -> &[(i64, Ticks)] {
            &self.chain[self.latest..]
        }
    }

    impl Model {
        /// The state and clock after the first `n` held operations.
        fn replay(&self, n: usize) -> (i64, Ticks) {
            let (mut value, mut clock) = self.base;
            for op in &self.ops[..n] {
                if le(op.to, clock) {
                    continue;
                }
                assert!(
                    le(op.from, clock) && op.from[op.source] == clock[op.source],
                    "the model's own log replays: {op:?} on {clock:?}"
                );
                clock[op.source] += 1;
                value += op.value;
            }
            (value, clock)
        }

        fn now(&self) -> (i64, Ticks) {
            self.replay(self.ops.len())
        }

        /// The held operations the base does not cover.
        fn pending(&self) -> usize {
            self.ops.len()
                - self
                    .ops
                    .iter()
                    .take_while(|op| le(op.to, self.base.1))
                    .count()
        }

        /// The seed: on an empty store, any pair is a prefix.
        fn seed(&mut self, store: &mut MemoryStore, value: i64, rng: &mut Rng) {
            let clock = [0; 3];
            store
                .save_snapshot(&GA3::scalar(value as f64), &clock_of(clock, rng.next()))
                .unwrap();
            self.base = (value, clock);
            self.chain = vec![(value, clock)];
            self.latest = 0;
            self.ever = self.chain.clone();
            self.snapshots = 1;
        }

        /// Append, predicted first and in the store's order — shape,
        /// prerequisite, duplicate — then compared.
        // The model predicts, then asserts what the store returned; the
        // outcome is what the caller counts.
        #[allow(clippy::panic_in_result_fn)]
        fn append(
            &mut self,
            store: &mut MemoryStore,
            op: Op,
            rng: &mut Rng,
        ) -> Result<(), DeltaApplyError> {
            let (_, current) = self.now();
            let expected = if next(op.from, op.source) != op.to {
                Err(DeltaApplyError::NotOneTick)
            } else if !le(op.from, current) {
                Err(DeltaApplyError::MissingPrerequisite)
            } else if op.from[op.source] != current[op.source] {
                Err(DeltaApplyError::DuplicateOperation)
            } else {
                Ok(())
            };
            let got = store.append_operation(op.delta(rng.next(), rng.next()));
            assert_eq!(got, expected, "{op:?} on {current:?}");
            if got.is_ok() {
                self.ops.push(op);
                self.ever_ops.push(op);
                let prefix = self.now();
                self.chain.push(prefix);
                self.ever.push(prefix);
            }
            got
        }

        /// Save, predicted first: accepted exactly when the pair is a
        /// prefix of the history the store holds.
        // The model predicts, then asserts what the store returned; the
        // outcome is what the caller counts.
        #[allow(clippy::panic_in_result_fn)]
        fn save(
            &mut self,
            store: &mut MemoryStore,
            value: i64,
            clock: Ticks,
            rng: &mut Rng,
        ) -> Result<(), DeltaApplyError> {
            let at = self
                .checkpoints()
                .iter()
                .position(|prefix| *prefix == (value, clock));
            let got = store.save_snapshot(&GA3::scalar(value as f64), &clock_of(clock, rng.next()));
            assert_eq!(
                got,
                at.map(|_| ()).ok_or(DeltaApplyError::SnapshotNotPrefix),
                "snapshot {value} @ {clock:?}"
            );
            if got.is_ok() {
                self.latest += at.unwrap();
                self.base = (value, clock);
                self.snapshots += 1;
            }
            got
        }

        fn compact(&mut self, store: &mut MemoryStore, counts: &mut Counts) {
            let snapshot = store.compact();
            assert!(snapshot.is_some(), "an explicit compaction");
            self.absorb_compaction();
            counts.compactions += 1;
        }

        /// The store's log is its frontier: nothing held, the base the
        /// state of the whole log, one more snapshot.
        fn absorb_compaction(&mut self) {
            self.base = self.now();
            self.ops.clear();
            self.chain = vec![self.base];
            self.latest = 0;
            self.snapshots += 1;
        }

        /// One random step of one random kind.
        fn step(&mut self, store: &mut MemoryStore, rng: &mut Rng, counts: &mut Counts) {
            let bits = rng.next();
            match bits % 17 {
                11 => self.compact(store, counts),
                0..=10 => self.append_step(bits % 17, store, rng, counts),
                _ => self.snapshot_step(bits % 17, store, rng, counts),
            }

            // The store compacted on its own once four operations pend:
            // its log is its frontier now.
            if self.auto_compact && self.ops.len() == 4 {
                assert_eq!(store.stats().operation_count, 0, "the store auto-compacted");
                self.absorb_compaction();
                counts.compactions += 1;
            }
        }

        /// Kinds 0–10: an operation offered to the log.
        fn append_step(
            &mut self,
            kind: u64,
            store: &mut MemoryStore,
            rng: &mut Rng,
            counts: &mut Counts,
        ) {
            let source = rng.below(3) as usize;
            let other = (source + 1) % 3;
            let current = self.now().1;
            let value = i64::try_from(rng.below(11)).unwrap() - 4;
            // The operation, and the kind it is counted as.
            let (kind, op) = match kind {
                // On an ancestor of the current state — unless the source
                // is still at zero, when that is the current tick.
                4 => {
                    let mut from = current;
                    let kind = if current[source] > 0 {
                        from[source] = rng.below(current[source]);
                        Kind::Ancestor
                    } else {
                        Kind::Ordinary
                    };
                    (
                        kind,
                        Op {
                            value,
                            source,
                            from,
                            to: next(from, source),
                        },
                    )
                }
                // A tick the log has seen, with a dependency it has not.
                5 => {
                    let mut from = current;
                    from[source] = current[source].saturating_sub(1);
                    from[other] += 1;
                    (
                        Kind::ReusedUnseen,
                        Op {
                            value,
                            source,
                            from,
                            to: next(from, source),
                        },
                    )
                }
                // Ahead of its own tick: no operation of this source can
                // have produced the state it was computed on.
                6 => {
                    let mut from = current;
                    from[source] += 1;
                    (
                        Kind::Ahead,
                        Op {
                            value,
                            source,
                            from,
                            to: next(from, source),
                        },
                    )
                }
                // An operation the log once took.
                7 if !self.ever_ops.is_empty() => {
                    let n = self.ever_ops.len();
                    let op = self.ever_ops[rng.below(n as u64) as usize];
                    (Kind::Redelivery, op)
                }
                // A jump of two ticks.
                8 => (
                    Kind::Jump,
                    Op {
                        value,
                        source,
                        from: current,
                        to: next(next(current, source), source),
                    },
                ),
                // Another node's tick.
                9 => (
                    Kind::CrossTick,
                    Op {
                        value,
                        source,
                        from: current,
                        to: next(current, other),
                    },
                ),
                // No tick at all.
                10 => (
                    Kind::Unticked,
                    Op {
                        value,
                        source,
                        from: [0; 3],
                        to: [0; 3],
                    },
                ),
                // On the current state.
                _ => (
                    Kind::Ordinary,
                    Op {
                        value,
                        source,
                        from: current,
                        to: next(current, source),
                    },
                ),
            };
            counts.tally(kind, self.append(store, op, rng));
        }

        /// Kinds 12–16: a snapshot offered to the store.
        fn snapshot_step(
            &mut self,
            kind: u64,
            store: &mut MemoryStore,
            rng: &mut Rng,
            counts: &mut Counts,
        ) {
            match kind {
                // At a prefix the latest has left behind — when there is
                // one.
                13 => match self.stale(rng) {
                    Some((value, clock)) => {
                        counts.tally(Kind::Stale, self.save(store, value, clock, rng));
                    }
                    None => counts.tally(Kind::Checkpoint, self.save_a_checkpoint(store, rng)),
                },
                // Another value at a prefix's clock.
                14 => counts.tally(Kind::WrongValue, self.save_another_value(store, rng)),
                // A pending operation's tick, named without the
                // prerequisite it was computed on — when an operation has
                // a dependency.
                15 => match self.partial_claim() {
                    Some(to) => counts.tally(Kind::PartialClaim, self.save(store, 0, to, rng)),
                    None => counts.tally(Kind::WrongValue, self.save_another_value(store, rng)),
                },
                // A state that is not eight finite coefficients.
                16 => {
                    let before = store.stats().snapshot_count;
                    let clock = clock_of(self.base.1, rng.next());
                    assert_eq!(
                        store.save_snapshot(&GA3::scalar(f64::NAN), &clock),
                        Err(DeltaApplyError::SnapshotNotFinite)
                    );
                    assert_eq!(store.stats().snapshot_count, before, "nothing saved");
                    counts.tally(Kind::NonFinite, Err(DeltaApplyError::SnapshotNotFinite));
                }
                // At a prefix the store holds.
                _ => counts.tally(Kind::Checkpoint, self.save_a_checkpoint(store, rng)),
            }
        }

        fn save_a_checkpoint(
            &mut self,
            store: &mut MemoryStore,
            rng: &mut Rng,
        ) -> Result<(), DeltaApplyError> {
            let n = self.checkpoints().len();
            let (value, clock) = self.checkpoints()[rng.below(n as u64) as usize];
            self.save(store, value, clock, rng)
        }

        fn save_another_value(
            &mut self,
            store: &mut MemoryStore,
            rng: &mut Rng,
        ) -> Result<(), DeltaApplyError> {
            let n = self.checkpoints().len();
            let (value, clock) = self.checkpoints()[rng.below(n as u64) as usize];
            self.save(store, value + 547, clock, rng)
        }

        /// A held operation's clock with one dependency's tick removed.
        fn partial_claim(&self) -> Option<Ticks> {
            self.ops.iter().find_map(|op| {
                (0..3).find(|z| *z != op.source && op.to[*z] > 0).map(|z| {
                    let mut to = op.to;
                    to[z] = 0;
                    to
                })
            })
        }

        /// A prefix the latest snapshot has left behind, if there is one.
        fn stale(&self, rng: &mut Rng) -> Option<(i64, Ticks)> {
            let left: Vec<_> = self
                .ever
                .iter()
                .filter(|p| !self.checkpoints().contains(p))
                .collect();
            (!left.is_empty()).then(|| *left[rng.below(left.len() as u64) as usize])
        }

        /// Both recovery paths and `stats` say what the model does.
        fn agrees_with(&self, store: &MemoryStore, seed: u64, step: usize) {
            let (value, clock) = self.now();
            let pending = self.pending();
            let context = format!("seed {seed} step {step}");

            let recovered = recover_state(store).unwrap().unwrap();
            assert_eq!(recovered.state.scalar_part(), value as f64, "{context}");
            assert_eq!(ticks_of(&recovered.clock), clock, "{context}");
            assert_eq!(recovered.operations_replayed, pending, "{context}");
            assert_eq!(
                store.get_current_state().unwrap().unwrap().scalar_part(),
                value as f64,
                "{context}"
            );
            let stats = store.stats();
            assert_eq!(stats.pending_operations, pending, "{context}");
            assert_eq!(stats.operation_count, self.ops.len(), "{context}");
            assert_eq!(
                stats.snapshot_count,
                self.snapshots.min(self.retention.max(1)),
                "{context}"
            );
            assert_eq!(
                store.operations_since(&clock_of(self.base.1, 0)).len(),
                pending,
                "{context}"
            );
            assert!(
                store.operations_since(&clock_of(clock, 0)).is_empty(),
                "{context}"
            );
            let latest = store.load_latest_snapshot().unwrap();
            assert_eq!(latest.state.scalar_part(), self.base.0 as f64, "{context}");
            assert_eq!(ticks_of(&latest.clock), self.base.1, "{context}");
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
