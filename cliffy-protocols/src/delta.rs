// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! State delta computation for efficient synchronization
//!
//! This module provides geometric delta computation between states,
//! enabling bandwidth-efficient synchronization in distributed systems.
//!
//! # Key Concepts
//!
//! - **Delta**: The minimal transformation to go from one state to another
//! - **Encoding**: `Additive` (the difference), or `Compressed` (a scalar
//!   factor in log space) where the difference cancels — see
//!   [`StateDelta::between`] for which is chosen and when a pair is refused
//! - **Batching**: Combine multiple deltas into single compound transformations
//!
//! # Example
//!
//! ```rust
//! use cliffy_protocols::delta::{compute_delta, apply_additive_delta};
//! use cliffy_core::GA3;
//!
//! let from = GA3::scalar(1.0);
//! let to = GA3::scalar(5.0);
//!
//! // Compute the delta between states
//! let delta = compute_delta(&from, &to);
//!
//! // Apply delta to reconstruct target state
//! let mut state = from.clone();
//! apply_additive_delta(&mut state, &delta);
//!
//! assert!((state.scalar_part() - to.scalar_part()).abs() < 1e-10);
//! ```

use crate::serde_ga3;
use crate::VectorClock;
use cliffy_core::GA3;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use uuid::Uuid;

/// A state delta representing the transformation between two states.
///
/// Deltas can be represented in different forms:
/// - `Additive`: Simple difference (to - from)
/// - `Multiplicative`: Versor/rotor transformation (never selected by
///   [`StateDelta::between`])
/// - `Compressed`: log-space rescale, for pairs where it reconstructs the
///   target more closely than the difference does
///
/// Every encoding carries one eight-coefficient GA3 and estimates the same
/// size ([`StateDelta::estimated_size`]). Serialized length depends on the
/// codec: in JSON the tag makes `Compressed` two bytes longer than
/// `Additive` for the same transform (216 against 214).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateDelta {
    /// The delta transformation
    #[serde(with = "serde_ga3")]
    pub transform: GA3,
    /// Type of delta encoding
    pub encoding: DeltaEncoding,
    /// The clock of the state the delta was computed on. A
    /// [`GeometricStore`](crate::storage::GeometricStore) applies the delta
    /// only to a state whose clock reaches this one.
    pub from_clock: VectorClock,
    /// The clock after the operation: `from_clock` with the source's count
    /// up by exactly one. This is what a store requires of an operation —
    /// see [`DeltaApplyError::NotOneTick`] — and what tells an operation
    /// already applied from one never seen.
    pub to_clock: VectorClock,
    /// The node whose operation this is: the one whose count `to_clock`
    /// advances.
    pub source_node: Uuid,
}

/// One encoding of a transition — the transform that carries it, and how
/// far applying that transform lands from the target.
struct Candidate {
    encoding: DeltaEncoding,
    transform: GA3,
    deviation: f64,
}

/// How the delta is encoded
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeltaEncoding {
    /// Simple additive delta: result = state + delta
    Additive,
    /// Multiplicative (sandwich) delta: result = delta * state * reverse(delta).
    ///
    /// [`StateDelta::between`] never selects it; it is kept for parity with
    /// tsukoshi's `DeltaEncoding` and for callers who build one by hand.
    Multiplicative,
    /// Compressed log-space: result = exp(delta) * state, where `delta` is
    /// the scalar `ln(‖to‖) - ln(‖from‖)`.
    ///
    /// A pure rescale, so faithful only when `to` is a non-negative scalar
    /// multiple of `from`. The transform must be a scalar: `exp` of
    /// anything else changes the state's grade, not its scale, and
    /// [`apply_delta`] refuses it. How closely it reconstructs is a
    /// measurement, not a bound in ulps: through the log/exp round trip
    /// `1e-11 -> 1e-20` lands four ulps off and `1 -> 1e-6` two, and from
    /// `1e300`, 107 ulps off at `1` (2.4e-14 relative) and 422 at `1e-5`
    /// (7.1e-14). What is
    /// guaranteed is the relative test [`StateDelta::between`] applies:
    /// every coefficient within [`FIDELITY_TOLERANCE`] of the target's
    /// largest. It is kept for parity with tsukoshi's `DeltaEncoding`.
    Compressed,
}

impl StateDelta {
    /// Create a new additive delta.
    #[must_use]
    pub const fn additive(
        transform: GA3,
        from_clock: VectorClock,
        to_clock: VectorClock,
        source_node: Uuid,
    ) -> Self {
        Self {
            transform,
            encoding: DeltaEncoding::Additive,
            from_clock,
            to_clock,
            source_node,
        }
    }

    /// Create a new multiplicative (versor) delta.
    #[must_use]
    pub const fn multiplicative(
        transform: GA3,
        from_clock: VectorClock,
        to_clock: VectorClock,
        source_node: Uuid,
    ) -> Self {
        Self {
            transform,
            encoding: DeltaEncoding::Multiplicative,
            from_clock,
            to_clock,
            source_node,
        }
    }

    /// Create a compressed (log-space) delta by hand.
    ///
    /// `transform` must be a scalar, the logarithm of the scale factor: a
    /// compressed delta is a rescale by `exp(transform)`, and `exp` of a
    /// transform with a vector or bivector part produces something else.
    /// The result may be inapplicable to every state all the same
    /// ([`apply_delta`] refuses it rather than substituting another
    /// operation: the factor `exp(transform)` must be a normal, finite
    /// scalar). Prefer [`StateDelta::between`], which selects this
    /// encoding only where it reconstructs the target.
    #[must_use]
    pub const fn compressed(
        transform: GA3,
        from_clock: VectorClock,
        to_clock: VectorClock,
        source_node: Uuid,
    ) -> Self {
        Self {
            transform,
            encoding: DeltaEncoding::Compressed,
            from_clock,
            to_clock,
            source_node,
        }
    }

    /// The delta from `from` to `to`, in whichever encoding reconstructs
    /// `to` — or an error when neither can.
    ///
    /// An encoding *reconstructs* `to` when applying it to `from` gives
    /// every coefficient of `to` to within [`FIDELITY_TOLERANCE`] of the
    /// target's largest coefficient. The test is made exactly on its three
    /// binary64 numbers — the deviation, the tolerance, the scale — never
    /// on the rounded product; the deviation itself, `to − reconstruction`,
    /// is a rounded subtraction, so the coefficient error it stands for
    /// can exceed the bound by up to half an ulp of that rounded deviation
    /// — at most half an ulp of the bound itself: `2^-87`, `6.5e-17` of a
    /// bound of `1e-10`, and never more than `2^-53` of a normal bound. In
    /// the pinned example, `(1e20, -1e-10) -> (1, 1e-10)`, the exact excess
    /// is `9.999999999999992e-31`: `1e-20` of the bound (review round 4,
    /// R4.10; round 5, R5.13, on "one part in `1e20`", the example read as
    /// a bound). Both candidates are tried while the two states are in
    /// hand:
    ///
    /// - Of the encodings that reconstruct `to`, the one whose
    ///   reconstruction sits closer, coefficient by coefficient, is
    ///   chosen; `Additive` wins a tie. (Review round 3, R3.10: `1.0 ->
    ///   1e-6` used to take the additive form, 135,795 ulps off and within
    ///   tolerance, over a compressed form two ulps off.)
    /// - `Additive` is measured by the same tolerance, not exact by
    ///   construction: `0.2 + (0.9 - 0.2)` is `0.8999999999999999`, one ulp
    ///   short, with no overflow and no cancellation. Under cancellation
    ///   it loses the target entirely — the additive delta of `1.0 ->
    ///   1e-20` is `-1.0`, which reconstructs `0.0`.
    /// - `Compressed` is a pure rescale, so it is *exactly* faithful only
    ///   when `to` is a non-negative scalar multiple of `from`; it is
    ///   accepted whenever it reconstructs `to` within the tolerance,
    ///   which a pair one rounding off collinear does — `(1e20, -5e-7)`
    ///   → `(1, 1e-10)` takes the compressed form (review round 5,
    ///   R5.13).
    /// - Neither reconstructs when the transition changes direction —
    ///   `(1, 1) -> (1e-20, 0)` under cancellation, `2^-1019 ->
    ///   -5,000,000,001·2^-1074` by a sign a rescale cannot carry and a
    ///   difference one quantum outside the exact bound — overflows
    ///   (`MAX -> -MAX`), or needs a factor too small to be an `f64`
    ///   (`1e300 -> 1e-26`). Those pairs are refused — a delta is never
    ///   emitted that reconstructs something else. A subnormal scale alone
    ///   refuses nothing: `1.78e-307 -> 2.47e-314` takes the compressed
    ///   form and reconstructs exactly.
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::Unrepresentable`] when neither encoding
    /// reconstructs `to`, or when either state has a non-finite
    /// coefficient.
    pub fn between(
        from: &GA3,
        to: &GA3,
        from_clock: VectorClock,
        to_clock: VectorClock,
        source_node: Uuid,
    ) -> Result<Self, DeltaApplyError> {
        if !all_finite(from) || !all_finite(to) {
            return Err(DeltaApplyError::Unrepresentable);
        }
        let scale = max_abs(to);
        let eligible = |deviation: f64| within_tolerance(deviation, FIDELITY_TOLERANCE, scale);

        // Each encoding that can be built, with how far its reconstruction
        // sits from `to`.
        let difference = to - from;
        let additive = all_finite(&difference).then(|| Candidate {
            encoding: DeltaEncoding::Additive,
            transform: difference.clone(),
            deviation: deviation(&(from + &difference), to),
        });
        let compressed =
            compressed_reconstruction(from, to).map(|(transform, reconstructed)| Candidate {
                encoding: DeltaEncoding::Compressed,
                transform,
                deviation: deviation(&reconstructed, to),
            });

        // Of the encodings that reconstruct `to`, the closer one; additive
        // wins a tie.
        let chosen = match (&additive, &compressed) {
            (Some(a), Some(c)) if eligible(a.deviation) && eligible(c.deviation) => {
                Some(if a.deviation <= c.deviation { a } else { c })
            }
            (Some(a), _) if eligible(a.deviation) => Some(a),
            (_, Some(c)) if eligible(c.deviation) => Some(c),
            _ => None,
        };
        match chosen {
            Some(candidate) if candidate.encoding == DeltaEncoding::Additive => Ok(Self::additive(
                candidate.transform.clone(),
                from_clock,
                to_clock,
                source_node,
            )),
            Some(candidate) => Ok(Self::compressed(
                candidate.transform.clone(),
                from_clock,
                to_clock,
                source_node,
            )),
            None => Err(DeltaApplyError::Unrepresentable),
        }
    }

    /// Check that this delta's transform is applicable to any state: the
    /// state-independent part of [`apply_delta`]'s contract. A compressed
    /// transform must have a usable exponential — finite, and a normal
    /// scalar, so that it is a factor without loss. `exp(-750)` is `0.0`
    /// in `f64` and `exp(-745)` a two-bit subnormal; applying either
    /// silently rescaled a state to `0.0` or to a quarter of its value.
    ///
    /// A compressed transform must also be a scalar: `exp` of a transform
    /// with a vector or bivector part is not a rescale — `exp(e1)` is
    /// `cosh(1) + sinh(1) e1`, and turned the scalar `1` into
    /// `1.543 + 1.175 e1` (review round 3, R3.11).
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::CompressedExpFailed`] for a compressed delta whose
    /// transform is not a scalar, or whose exponential is not a usable
    /// factor.
    pub fn check_transform(&self) -> Result<(), DeltaApplyError> {
        if self.encoding == DeltaEncoding::Compressed && !compressed_factor(&self.transform) {
            return Err(DeltaApplyError::CompressedExpFailed);
        }
        Ok(())
    }

    /// Approximate size of this delta in bytes, for bandwidth estimation.
    ///
    /// The same for every encoding: one GA3 and fixed overhead. It is not
    /// the serialized length, which depends on the codec and on the values.
    #[must_use]
    pub const fn estimated_size(&self) -> usize {
        // 8 coefficients * 8 bytes each + overhead
        8 * 8 + 32
    }

    /// Whether a state whose clock is `state_clock` reaches this delta's
    /// `from_clock`: the prerequisite half of applicability, and only
    /// that. A store also requires the delta to be one tick of its source
    /// and its tick not to be covered already —
    /// [`GeometricStore::append_operation`](crate::storage::GeometricStore::append_operation)
    /// answers `DuplicateOperation` and `NotOneTick` to deltas this
    /// answers `true` for, a redelivery and a jump of two ticks among
    /// them (review round 5, R5.12). And no clock comparison certifies
    /// *which payload* a tick carried: a source that ticks once per
    /// operation is what makes a covered tick mean "applied".
    #[must_use]
    pub fn is_applicable_to(&self, state_clock: &VectorClock) -> bool {
        self.from_clock.at_or_before(state_clock)
    }
}

/// Compute the raw additive difference between two states.
///
/// For a [`StateDelta`] with its encoding chosen — and refused when
/// neither encoding can represent the transition — use
/// [`StateDelta::between`].
#[must_use]
pub fn compute_delta(from: &GA3, to: &GA3) -> GA3 {
    to - from
}

/// Reconstruction tolerance, relative to the target's scale.
///
/// How far, as a fraction of the target's largest coefficient, a
/// reconstruction may sit from the target and still count as
/// reconstructing it. The anchors, measured and pinned
/// (`fidelity_anchors_are_as_stated`): an encoding that works lands within
/// ~1e-15 relative (a few ulp through log/exp); accepted cases from one
/// source, `1e300`, are `2.4e-14` relative at target `1` (107 ulps of
/// `1.0`) and `7.1e-14` at target `1e-5` (422 ulps) — examples from the
/// probe set, not a bound in ulps: the threshold is the tolerance, and a
/// reconstruction may sit anywhere under it (review round 5, R5.14, on
/// the word "loosest"); and the bound is the boundary itself — `(1e20,
/// 0) -> (1, 1e-10)` is accepted with a deviation exactly `1e-10`, and
/// one ulp more in the target is refused.
pub const FIDELITY_TOLERANCE: f64 = 1e-10;

/// The compressed (log-space) transform taking `from` towards `to`, when
/// that form is computable.
///
/// Computable when both norms are finite and `from` is nonzero, the scalar
/// `ln(‖to‖) - ln(‖from‖)` is finite (a difference, not a ratio — the
/// ratio goes subnormal below `1e-308` and loses precision), and its
/// exponential is a normal, finite factor. Whether this is the right
/// encoding for the pair is [`StateDelta::between`]'s decision.
#[must_use]
pub fn compressed_transform(from: &GA3, to: &GA3) -> Option<GA3> {
    compressed_reconstruction(from, to).map(|(transform, _)| transform)
}

/// The compressed transform, with what it reconstructs, when computable.
fn compressed_reconstruction(from: &GA3, to: &GA3) -> Option<(GA3, GA3)> {
    let from_mag = from.coefficient_norm();
    let to_mag = to.coefficient_norm();
    if !from_mag.is_finite() || from_mag == 0.0 || !to_mag.is_finite() {
        return None;
    }
    let log_ratio = to_mag.ln() - from_mag.ln();
    if !log_ratio.is_finite() {
        return None;
    }
    let transform = GA3::scalar(log_ratio);
    if !compressed_factor(&transform) {
        return None;
    }
    let reconstructed = transform.exp().ok()?.geometric_product(from);
    all_finite(&reconstructed).then_some((transform, reconstructed))
}

/// Whether `transform` is a scalar whose `exp` is a factor that can be
/// applied without loss:
/// it exists, every coefficient is finite, none is subnormal, and the
/// scalar part is a normal number — the one that underflows to `0.0` for a
/// large negative transform.
fn compressed_factor(transform: &GA3) -> bool {
    // A rescale's logarithm is a scalar.
    if (1..8).any(|i| transform.get(i) != 0.0) {
        return false;
    }
    let Ok(exp) = transform.exp() else {
        return false;
    };
    all_finite(&exp)
        && exp.scalar_part().is_normal()
        && (0..8).all(|i| {
            let c = exp.get(i);
            c == 0.0 || c.is_normal()
        })
}

/// Largest coefficient-wise deviation of `reconstruction` from `to`.
fn deviation(reconstruction: &GA3, to: &GA3) -> f64 {
    (0..8)
        .map(|index| (reconstruction.get(index) - to.get(index)).abs())
        .fold(0.0, f64::max)
}

/// Largest absolute coefficient.
fn max_abs(mv: &GA3) -> f64 {
    (0..8).map(|index| mv.get(index).abs()).fold(0.0, f64::max)
}

pub(crate) fn all_finite(mv: &GA3) -> bool {
    (0..8).all(|index| mv.get(index).is_finite())
}

/// Whether `deviation <= tolerance * scale`, decided exactly.
///
/// The three are binary64 numbers; their product is not computed. The
/// rounded product can only be too permissive: it is the representable
/// number nearest the exact bound, so a deviation above the bound can sit
/// at or below it — never the reverse. At a subnormal `scale` that admitted
/// a relative error of `2e-10` (review round 3, R3.5: the bound was
/// `0.5000000001` quanta and rounded to a whole one); at ordinary scales it
/// admits deviations one bit outside.
fn within_tolerance(deviation: f64, tolerance: f64, scale: f64) -> bool {
    let (m, e) = decompose(deviation);
    if m == 0 {
        return true;
    }
    // The exact product: two 53-bit mantissas.
    let (mt, et) = decompose(tolerance);
    let (ms, es) = decompose(scale);
    let (p, ep) = (mt * ms, et + es);
    // `m * 2^e <= p * 2^ep`. Both are in [2^(k-1), 2^k) when their bit
    // lengths plus exponents are equal (k); then both fit in 127 bits once
    // scaled to the same exponent. Otherwise the larger `k` is the larger
    // number.
    let (lm, lp) = (bit_len(m), bit_len(p));
    match (lm + e).cmp(&(lp + ep)) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => (m << (127 - lm)) <= (p << (127 - lp)),
    }
}

/// A finite, non-negative `f64` as `mantissa * 2^exponent` with an integer
/// mantissa: `0 <= mantissa < 2^53`.
fn decompose(x: f64) -> (u128, i32) {
    let bits = x.to_bits();
    let exponent = i32::try_from((bits >> 52) & 0x7ff).unwrap_or(i32::MAX);
    let fraction = u128::from(bits & ((1u64 << 52) - 1));
    if exponent == 0 {
        // Zero or subnormal.
        (fraction, -1074)
    } else {
        (fraction | (1u128 << 52), exponent - 1075)
    }
}

fn bit_len(x: u128) -> i32 {
    i32::try_from(x.checked_ilog2().map_or(0, |n| n + 1)).unwrap_or(i32::MAX)
}

/// A delta that could not be built, or not applied. The state is left
/// untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaApplyError {
    /// A compressed (log-space) transform that is not a usable factor:
    /// it has a vector or bivector part (so `exp` would change the state's
    /// grade, not its scale); or amari-core reports non-convergence or a
    /// non-finite result for its exponential (the scalar `710` overflows);
    /// or it underflows — `exp(-750)` is `0.0` in `f64`, `exp(-745)` a
    /// two-bit subnormal. Adding the payload to the state instead is not
    /// any delta semantics, so the delta is refused rather than
    /// reinterpreted.
    CompressedExpFailed,
    /// Applying the delta produced a non-finite state (an additive delta
    /// whose sum overflows, for instance).
    NonFiniteResult,
    /// [`StateDelta::between`]: neither encoding reconstructs the target,
    /// or a state has a non-finite coefficient.
    Unrepresentable,
    /// [`GeometricStore::append_operation`](crate::storage::GeometricStore::append_operation):
    /// the store holds no snapshot, so
    /// there is no state to apply the delta against. It is not recorded.
    NoState,
    /// [`GeometricStore::append_operation`](crate::storage::GeometricStore::append_operation)
    /// or replay: the state's clock does not reach the delta's `from_clock`.
    /// An operation the delta was computed on top of is not in the log.
    /// Not recorded; a log that replays to this is not replayed.
    MissingPrerequisite,
    /// [`GeometricStore::append_operation`](crate::storage::GeometricStore::append_operation):
    /// the log's clock already covers the delta's `to_clock`. The operation
    /// was applied already, or reuses a tick. Not recorded, so never applied
    /// twice.
    DuplicateOperation,
    /// [`GeometricStore::append_operation`](crate::storage::GeometricStore::append_operation)
    /// or replay: the delta's `to_clock` is not its `from_clock` with its
    /// `source_node` ticked once — it carries no tick, claims more than one,
    /// or drops one. An operation is one tick of its source; a delta that
    /// is not cannot tell an operation already applied from one never seen.
    /// Not recorded.
    NotOneTick,
    /// [`GeometricStore::save_snapshot`](crate::storage::GeometricStore::save_snapshot):
    /// the log does not have the snapshot at any prefix of the history the
    /// store holds. A snapshot is its state *and* its clock: neither a
    /// clock that is not the clock after a prefix — one that names a tick
    /// only a pending operation brings, or one from before a compaction —
    /// nor the right clock with another value is accepted. Nothing is
    /// saved, and acknowledged operations stay acknowledged.
    SnapshotNotPrefix,
    /// [`GeometricStore::save_snapshot`](crate::storage::GeometricStore::save_snapshot):
    /// the snapshot's state has a coefficient that is not finite. Such a
    /// state is on no manifold, and does not serialize. Nothing is saved.
    SnapshotNotFinite,
}

impl std::fmt::Display for DeltaApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CompressedExpFailed => write!(
                f,
                "compressed delta is not a scalar with a usable exponential"
            ),
            Self::NonFiniteResult => write!(f, "delta application produced a non-finite state"),
            Self::Unrepresentable => {
                write!(f, "no delta encoding represents this state transition")
            }
            Self::NoState => write!(f, "the store holds no snapshot to apply the delta against"),
            Self::MissingPrerequisite => {
                write!(f, "the state's clock does not reach the delta's from_clock")
            }
            Self::DuplicateOperation => {
                write!(f, "the log's clock already covers the delta's to_clock")
            }
            Self::NotOneTick => write!(
                f,
                "the delta's target clock is not its source clock plus one tick of its source"
            ),
            Self::SnapshotNotPrefix => write!(
                f,
                "the log does not have this state at this clock at any prefix it holds"
            ),
            Self::SnapshotNotFinite => {
                write!(
                    f,
                    "the snapshot's state has a coefficient that is not finite"
                )
            }
        }
    }
}

impl std::error::Error for DeltaApplyError {}

/// Apply a delta to a state, modifying it in place.
///
/// Returns [`DeltaApplyError`] and leaves `state` untouched when the delta
/// cannot be applied. Every encoding refuses a non-finite result — a state
/// that is not eight finite coefficients is not a state. A `Compressed`
/// delta is applied only if `exp(transform)` is a usable factor; there is
/// no fallback to another operation.
///
/// A delta from [`StateDelta::between`] never fails on the state it was
/// computed from, under the same arithmetic. On any other state it can:
/// `between(0, MAX)` applied to `MAX` is [`DeltaApplyError::NonFiniteResult`].
/// A delta carries no source state to check against, so a caller applying
/// one elsewhere — a stale or concurrent base — handles `Err`.
///
/// # Errors
///
/// [`DeltaApplyError::CompressedExpFailed`] when the transform of a
/// compressed delta is not a scalar, or its exponential is not a usable
/// factor, or
/// [`DeltaApplyError::NonFiniteResult`] when the result is not finite.
/// `state` is unchanged either way.
pub fn apply_delta(state: &mut GA3, delta: &StateDelta) -> Result<(), DeltaApplyError> {
    delta.check_transform()?;
    let next = match delta.encoding {
        DeltaEncoding::Additive => &*state + &delta.transform,
        DeltaEncoding::Multiplicative => {
            // Sandwich product: delta * state * reverse(delta)
            let rev = delta.transform.reverse();
            delta
                .transform
                .geometric_product(state)
                .geometric_product(&rev)
        }
        DeltaEncoding::Compressed => {
            // Exponential application: exp(delta) * state. Fallible in
            // amari-core 0.25 (CORE-03/04); `check_transform` has already
            // established the exponential is a usable factor.
            let exp_delta = delta
                .transform
                .exp()
                .map_err(|_| DeltaApplyError::CompressedExpFailed)?;
            exp_delta.geometric_product(state)
        }
    };
    if !all_finite(&next) {
        return Err(DeltaApplyError::NonFiniteResult);
    }
    *state = next;
    Ok(())
}

/// Apply a raw additive delta to a state.
pub fn apply_additive_delta(state: &mut GA3, delta: &GA3) {
    *state = &*state + delta;
}

/// A batch of deltas that can be applied together.
///
/// Batching reduces network overhead when multiple deltas need to
/// be transmitted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaBatch {
    /// The deltas in this batch, in causal order
    pub deltas: Vec<StateDelta>,
    /// Combined clock covering all deltas
    pub combined_clock: VectorClock,
}

impl DeltaBatch {
    /// Create a new empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self {
            deltas: Vec::new(),
            combined_clock: VectorClock::new(),
        }
    }

    /// Add a delta to the batch.
    pub fn push(&mut self, delta: StateDelta) {
        self.combined_clock.update(&delta.to_clock);
        self.deltas.push(delta);
    }

    /// Check if the batch is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.deltas.is_empty()
    }

    /// Get the number of deltas in the batch.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.deltas.len()
    }

    /// Combine all additive deltas into a single delta.
    ///
    /// This only works for additive deltas; mixed batches are not combined.
    #[must_use]
    pub fn combine_additive(&self) -> Option<GA3> {
        if self.deltas.is_empty() {
            return None;
        }

        // Check all deltas are additive
        if !self
            .deltas
            .iter()
            .all(|d| d.encoding == DeltaEncoding::Additive)
        {
            return None;
        }

        // Sum all transforms
        let combined = self
            .deltas
            .iter()
            .fold(GA3::zero(), |acc, d| &acc + &d.transform);

        Some(combined)
    }

    /// Apply all deltas in the batch to a state, in order.
    ///
    /// Atomic: applied to a scratch copy and committed only if every delta
    /// applies, so a failure ([`DeltaApplyError`]) leaves `state` untouched
    /// rather than partially updated.
    ///
    /// # Errors
    /// The first [`DeltaApplyError`] a delta in the batch raises, exactly
    /// as [`apply_delta`] would.
    pub fn apply_to(&self, state: &mut GA3) -> Result<(), DeltaApplyError> {
        let mut next = state.clone();
        for delta in &self.deltas {
            apply_delta(&mut next, delta)?;
        }
        *state = next;
        Ok(())
    }

    /// Get the estimated total size in bytes.
    #[must_use]
    pub fn estimated_size(&self) -> usize {
        self.deltas.iter().map(StateDelta::estimated_size).sum()
    }
}

impl Default for DeltaBatch {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute the size savings from using deltas vs full state sync.
///
/// Returns (`delta_size`, `full_size`, `savings_ratio`).
#[must_use]
pub fn compute_savings(delta: &StateDelta, _full_state: &GA3) -> (usize, usize, f64) {
    let delta_size = delta.estimated_size();
    let full_size = 8 * 8; // 8 coefficients * 8 bytes

    let savings = if full_size > 0 {
        1.0 - (delta_size as f64 / full_size as f64)
    } else {
        0.0
    };

    (delta_size, full_size, savings)
}

#[cfg(test)]
mod tests {

    // The contract of a delta built by `between`, stated so it can be
    // checked on any implementation: either applying it reconstructs the
    // target to within tolerance, or the pair is refused / applying fails.
    // Never a silent wrong answer. (Round 2: `1.1e308 → −8e307`
    // reconstructed `+8e307`; `1e-11 → 1e-30` reconstructed `0.0`;
    // `1e300 → 1e-26` reconstructed `0.0`; `1e300 → 1e-20` was off by
    // 1.6e-5; `(1, 1) → (1e-20, 5e-21)` lost a component.)
    #[test]
    fn a_delta_either_reconstructs_its_target_or_is_refused() {
        #[derive(Debug, PartialEq, Eq, Clone, Copy)]
        enum Outcome {
            Additive,
            Compressed,
            Refused,
        }
        use Outcome::*;
        let node = Uuid::nil();
        let mut cases: Vec<(GA3, GA3, Outcome)> = [
            (0.0, 2.0, Additive),
            (1.0, 2.0, Additive),
            (1.0, 1e-20, Compressed),
            // Below the old absolute floor: the floor defeated the choice.
            (1e-11, 1e-20, Compressed),
            (1e-11, 1e-30, Compressed),
            (1e-9, 1e300, Additive),
            // 107 ulp off — an accepted case, not a bound on ulps; within
            // tolerance (review round 5, R5.14, on "the loosest").
            (1e300, 1.0, Compressed),
            // The factor exp(T) is not a normal f64.
            (1e300, 1e-26, Refused),
            (1e300, 1e-20, Refused),
            (1e300, 1e-24, Refused),
            // A sign change the additive difference cannot carry.
            (1.1e308, -8e307, Refused),
            (f64::MAX, -f64::MAX, Refused),
            (1e308, -1e308, Refused),
            (1.0, 0.0, Additive),
            (1.0, f64::NAN, Refused),
            // Round 3, R3.5: at a subnormal scale the bound rounds up to a
            // whole quantum, and admitted the additive form a quantum off.
            // The exact bound refuses that form; the compressed one
            // reconstructs the target exactly.
            (
                1.780_059_086_805_761_1e-307,
                2.470_328_229_7e-314,
                Compressed,
            ),
            // Round 3, R3.10: additive is within tolerance at 135,795 ulps;
            // compressed reconstructs two ulps off, and is the closer one.
            (1.0, 1e-6, Compressed),
        ]
        .into_iter()
        .map(|(x, y, o)| (GA3::scalar(x), GA3::scalar(y), o))
        .collect();
        cases.push((
            v(1.0, 1.0, 0.0),
            GA3::from_coefficients(vec![0.0, 1e-20, 5e-21, 0.0, 0.0, 0.0, 0.0, 0.0]),
            Refused,
        ));
        cases.push((GA3::scalar(1e308), GA3::scalar(f64::MAX), Additive));
        // Round 2, R2.11: `1 -> (1e-20, 5e-21, 0)` selected `Compressed` —
        // the largest absolute error improved while an exactly additive
        // component disappeared. Not a rescale: refused.
        cases.push((
            v(1.0, 0.0, 0.0),
            GA3::from_coefficients(vec![0.0, 1e-20, 5e-21, 0.0, 0.0, 0.0, 0.0, 0.0]),
            Refused,
        ));
        for (from, to, expected) in &cases {
            let built = StateDelta::between(from, to, VectorClock::new(), VectorClock::new(), node);
            let got = match &built {
                Err(DeltaApplyError::Unrepresentable) => Refused,
                Err(other) => panic!("unexpected error {other:?} for {from:?} -> {to:?}"),
                Ok(delta) if delta.encoding == DeltaEncoding::Additive => Additive,
                Ok(_) => Compressed,
            };
            assert_eq!(got, *expected, "encoding for {from:?} -> {to:?}");
            let mut state = from.clone();
            let before = bits(&state);
            let applied = built.and_then(|delta| apply_delta(&mut state, &delta));
            if applied.is_ok() {
                let scale = max_abs(to);
                let err = deviation(&state, to);
                assert!(
                    all_finite(&state) && within_tolerance(err, FIDELITY_TOLERANCE, scale),
                    "{:?} -> {:?}: reconstructed {:?} (deviation {err:e}, scale {scale:e})",
                    from.scalar_part(),
                    to.scalar_part(),
                    state.scalar_part()
                );
            } else {
                assert_eq!(got, Refused, "a built delta never fails to apply");
                assert_eq!(bits(&state), before, "state untouched on refusal");
            }
        }
    }

    // A hand-built compressed delta whose exponential is not a normal,
    // finite factor is refused and leaves the state untouched.
    // (Round 2: `exp(-750)` underflowed to `0.0` and the state became `0.0`
    // instead of `1.9e-26`; `exp(-745)` gave a two-bit subnormal.)
    #[test]
    fn compressed_delta_with_unrepresentable_factor_is_refused() {
        let node = Uuid::nil();
        for (state, t) in [(1e300, -750.0), (1e300, -745.0), (1.0, 710.0)] {
            let mut s = GA3::scalar(state);
            let delta = StateDelta::compressed(
                GA3::scalar(t),
                VectorClock::new(),
                VectorClock::new(),
                node,
            );
            let before = bits(&s);
            assert!(apply_delta(&mut s, &delta).is_err(), "t = {t}");
            assert_eq!(bits(&s), before, "state untouched (t = {t})");
        }
    }

    // The additive result must be a state: an overflow to `inf` is refused,
    // not committed.
    #[test]
    fn additive_delta_with_non_finite_result_is_refused() {
        let node = Uuid::nil();
        let mut s = GA3::scalar(1e308);
        let delta = StateDelta::additive(
            GA3::scalar(1e308),
            VectorClock::new(),
            VectorClock::new(),
            node,
        );
        let before = bits(&s);
        assert_eq!(
            apply_delta(&mut s, &delta),
            Err(DeltaApplyError::NonFiniteResult)
        );
        assert_eq!(bits(&s), before);
    }
    use super::*;

    #[test]
    fn test_compute_additive_delta() {
        let from = GA3::scalar(3.0);
        let to = GA3::scalar(7.0);

        let delta = compute_delta(&from, &to);

        // Delta should be 4.0
        assert!((delta.scalar_part() - 4.0).abs() < 1e-10);
    }

    #[test]
    fn test_apply_additive_delta() {
        let from = GA3::scalar(3.0);
        let to = GA3::scalar(7.0);

        let delta_transform = compute_delta(&from, &to);
        let delta = StateDelta::additive(
            delta_transform,
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        );

        let mut state = from;
        apply_delta(&mut state, &delta).expect("additive deltas are applicable");

        assert!((state.scalar_part() - 7.0).abs() < 1e-10);
    }

    #[test]
    fn test_apply_multiplicative_delta() {
        // Create a rotor-like delta (simplified: scalar 2.0 for doubling)
        let delta = StateDelta::multiplicative(
            GA3::scalar(2.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        );

        let mut state = GA3::scalar(3.0);
        apply_delta(&mut state, &delta).expect("multiplicative deltas are total");

        // sandwich(2, 3, 2) = 2 * 3 * 2 = 12
        assert!((state.scalar_part() - 12.0).abs() < 1e-10);
    }

    #[test]
    fn test_apply_compressed_delta() {
        let delta = StateDelta::compressed(
            GA3::scalar(1.0), // e^1 ≈ 2.718
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        );

        let mut state = GA3::scalar(1.0);
        apply_delta(&mut state, &delta).expect("exp(1) is finite");

        // exp(1) * 1 ≈ 2.718
        let expected = std::f64::consts::E;
        assert!((state.scalar_part() - expected).abs() < 1e-10);
    }

    #[test]
    fn test_delta_batch_combine() {
        let mut batch = DeltaBatch::new();

        batch.push(StateDelta::additive(
            GA3::scalar(1.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        ));

        batch.push(StateDelta::additive(
            GA3::scalar(2.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        ));

        batch.push(StateDelta::additive(
            GA3::scalar(3.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        ));

        let combined = batch.combine_additive().unwrap();

        // 1 + 2 + 3 = 6
        assert!((combined.scalar_part() - 6.0).abs() < 1e-10);
    }

    #[test]
    fn test_delta_batch_apply() {
        let mut batch = DeltaBatch::new();

        batch.push(StateDelta::additive(
            GA3::scalar(1.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        ));

        batch.push(StateDelta::additive(
            GA3::scalar(2.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        ));

        let mut state = GA3::scalar(10.0);
        batch
            .apply_to(&mut state)
            .expect("additive deltas are applicable");

        // 10 + 1 + 2 = 13
        assert!((state.scalar_part() - 13.0).abs() < 1e-10);
    }

    #[test]
    fn test_delta_applicability() {
        let mut from_clock = VectorClock::new();
        let node = Uuid::new_v4();
        from_clock.tick(node);

        let mut to_clock = from_clock.clone();
        to_clock.tick(node);

        let delta =
            StateDelta::additive(GA3::scalar(1.0), from_clock.clone(), to_clock.clone(), node);

        // Delta should be applicable to state with from_clock
        assert!(delta.is_applicable_to(&from_clock));

        // Delta should be applicable to state with higher clock
        let mut higher_clock = from_clock.clone();
        higher_clock.tick(node);
        assert!(delta.is_applicable_to(&higher_clock));

        // Prerequisite only: at a state that already holds the delta's
        // tick — a redelivery — and for a jump of two ticks from a state
        // that reaches `from_clock`, this says `true`; the store refuses
        // both, `DuplicateOperation` and `NotOneTick`. (Review round 5,
        // R5.12.)
        assert!(delta.is_applicable_to(&to_clock));
        let jump = StateDelta::additive(
            GA3::scalar(99.0),
            VectorClock::new(),
            to_clock.clone(),
            node,
        );
        assert!(jump.is_applicable_to(&to_clock));
        let mut store = crate::storage::MemoryStore::new();
        crate::storage::GeometricStore::save_snapshot(&mut store, &GA3::scalar(1.0), &to_clock)
            .unwrap();
        assert_eq!(
            crate::storage::GeometricStore::append_operation(&mut store, delta),
            Err(DeltaApplyError::DuplicateOperation)
        );
        assert_eq!(
            crate::storage::GeometricStore::append_operation(&mut store, jump),
            Err(DeltaApplyError::NotOneTick)
        );
    }

    fn bits(mv: &GA3) -> Vec<u64> {
        (0..8).map(|i| mv.get(i).to_bits()).collect()
    }

    fn delta(from: &GA3, to: &GA3) -> StateDelta {
        StateDelta::between(
            from,
            to,
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        )
        .expect("the test pairs are representable")
    }

    fn v(x: f64, y: f64, z: f64) -> GA3 {
        GA3::from_vector(&amari_core::Vector::<3, 0, 0>::from_components(x, y, z))
    }

    // The tagged constructor's contract: it picks whichever encoding
    // reconstructs `to` more faithfully, and additive wins ties. The test
    // recomputes both candidates' deviations independently of `between`.
    // The pairs are the ones where the 0.4.0 path failed — an additive
    // difference tagged `Compressed` (0 -> 2 stayed 0), overflow (1e-9 ->
    // 1e300 became inf), a log-space payload added to the state (the `710`
    // case) — plus the cancellation pair (1.0 -> 1e-20), whose ADDITIVE
    // delta is `-1.0` and reconstructs `0.0`.
    #[test]
    fn between_picks_the_more_faithful_encoding() {
        let pairs = [
            (GA3::scalar(0.0), GA3::scalar(2.0)),
            (GA3::scalar(1e-9), GA3::scalar(1e300)),
            (GA3::scalar(1.0), GA3::scalar(1e-20)),
            (GA3::scalar(1.0), GA3::scalar(2.0)),
            (GA3::scalar(1.0), GA3::scalar(3.0)),
            (GA3::scalar(1.0), GA3::scalar(10.0)),
            (GA3::scalar(1.0), GA3::scalar(1e10)),
            (GA3::scalar(10.0), GA3::scalar(1.0)),
            (GA3::scalar(1.0), GA3::scalar(-2.0)),
            (GA3::scalar(1.0), GA3::scalar(0.0)),
            // `710.0f64.exp()` is `inf`: a transition to a non-finite state is
            // refused, not reconstructed. This is its finite neighbour.
            (GA3::scalar(1e-9), GA3::scalar(709.0f64.exp() * 1e-9)),
            (v(1.0, 2.0, 3.0), v(2.0, 4.0, 6.0)),
            (v(1.0, 2.0, 3.0), v(1.0, 2.0, 4.0)),
            (v(1.0, 0.0, 0.0), v(1e-17, 0.0, 0.0)),
            // Round 3, R3.10: additive is within tolerance, 135,795 ulps
            // off; compressed reconstructs two ulps off.
            (GA3::scalar(1.0), GA3::scalar(1e-6)),
        ];
        for (from, to) in &pairs {
            let delta = delta(from, to);
            let mut state = from.clone();
            apply_delta(&mut state, &delta).expect("a delta from `between` is always applicable");
            // Both candidates, and the rule applied to them: of the
            // encodings that reconstruct `to` within tolerance, the one
            // with the smaller deviation; additive on a tie. (Round 3,
            // R3.10: this reference still carried the absolute source floor
            // and a ratio, both superseded in round 2, and the rule it
            // stated was not the one `between` applied.)
            let additive = from + &(to - from);
            let additive_dev = deviation(&additive, to);
            let additive_ok = all_finite(&additive)
                && within_tolerance(additive_dev, FIDELITY_TOLERANCE, max_abs(to));
            let compressed_dev = compressed_transform(from, to)
                .and_then(|t| t.exp().ok())
                .map(|factor| deviation(&factor.geometric_product(from), to));
            let compressed_ok = compressed_dev
                .is_some_and(|d| within_tolerance(d, FIDELITY_TOLERANCE, max_abs(to)));
            let expected = match (additive_ok, compressed_ok) {
                (false, false) => panic!("{from:?} -> {to:?} is representable"),
                (true, false) => DeltaEncoding::Additive,
                (false, true) => DeltaEncoding::Compressed,
                (true, true) => {
                    if compressed_dev.is_some_and(|d| d < additive_dev) {
                        DeltaEncoding::Compressed
                    } else {
                        DeltaEncoding::Additive
                    }
                }
            };
            assert_eq!(delta.encoding, expected, "{from:?} -> {to:?}");
            let got = deviation(&state, to);
            match expected {
                DeltaEncoding::Additive => assert_eq!(got, additive_dev),
                DeltaEncoding::Compressed => {
                    let compressed = compressed_dev.expect("compressed is eligible");
                    assert!(
                        !additive_ok || compressed < additive_dev,
                        "compressed only when additive is out or worse"
                    );
                    assert_eq!(got, compressed);
                }
                DeltaEncoding::Multiplicative => {
                    panic!("`between` never emits multiplicative deltas")
                }
            }
        }
    }

    // R3.5, in bits. The reviewer's pair, built from bits: `2^-1019` and
    // 5,000,000,001 quanta. The additive form reconstructs one quantum low
    // — `2e-10` relative, inside the rounded bound, outside the exact one —
    // and was chosen. The compressed form reconstructs the target exactly.
    #[test]
    fn a_subnormal_target_is_not_admitted_a_quantum_off() {
        let (from, to) = (f64::from_bits(1 << 54), f64::from_bits(5_000_000_001));
        let delta = StateDelta::between(
            &GA3::scalar(from),
            &GA3::scalar(to),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        assert_eq!(delta.encoding, DeltaEncoding::Compressed);
        let mut state = GA3::scalar(from);
        apply_delta(&mut state, &delta).expect("applicable");
        assert_eq!(
            state.scalar_part().to_bits(),
            to.to_bits(),
            "the compressed form reconstructs the target exactly"
        );

        let additive = &GA3::scalar(from) + &GA3::scalar(to - from);
        assert_eq!(to.to_bits() - additive.scalar_part().to_bits(), 1);
        assert!(!within_tolerance(
            (additive.scalar_part() - to).abs(),
            FIDELITY_TOLERANCE,
            to
        ));
    }

    // The criterion is the *rounded* deviation, compared exactly. The
    // deviation `to − reconstruction` is itself a binary64 subtraction,
    // rounded before it is compared, so the actual coefficient error can
    // exceed the bound by up to half an ulp of the deviation. (Review
    // round 4, R4.10: the rustdoc read as a guarantee on the coefficients;
    // `(1e20, −1e-10) → (1, 1e-10)` takes the compressed form, whose `y`
    // reconstructs `−9.999999999999992e-31` — an exact error `1e-30` past
    // the bound — and the subtraction rounds it to exactly `1e-10`.)
    #[test]
    fn the_fidelity_criterion_is_on_the_rounded_deviation() {
        let from = v(1e20, -1e-10, 0.0);
        let to = v(1.0, 1e-10, 0.0);
        let delta = StateDelta::between(
            &from,
            &to,
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        assert_eq!(delta.encoding, DeltaEncoding::Compressed);
        let mut state = from.clone();
        apply_delta(&mut state, &delta).expect("applicable");
        assert_eq!(
            state.get(1).to_bits(),
            0.999_999_999_999_999_2_f64.to_bits()
        );
        assert_eq!(
            state.get(2).to_bits(),
            (-9.999_999_999_999_992e-31_f64).to_bits(),
            "0xb9b4484bfeebc29b"
        );
        // The rounded deviation sits exactly at the bound; the exact one
        // is past it. `0.2 + 0.1`-style, there is no representable number
        // between the reconstruction's `y` and `to`'s but the rounded one.
        let excess = (to.get(2) - (to.get(2) - state.get(2))) - state.get(2);
        assert_eq!(((to.get(2) - state.get(2)).abs() - to.get(2)).to_bits(), 0);
        assert!(within_tolerance(
            (to.get(2) - state.get(2)).abs(),
            FIDELITY_TOLERANCE,
            1.0
        ));
        // How far past the bound, exactly: `1e-20` of it here. The most
        // any deviation that rounds to this bound can be past it is half
        // an ulp of the bound, `2^-87`: `6.5e-17` of it. (Review round 5,
        // R5.13, on "one part in `1e20`" — an example read as a bound.)
        assert_eq!(excess, 9.999_999_999_999_992e-31);
        assert_eq!(excess / FIDELITY_TOLERANCE, 9.999_999_999_999_992e-21);
        let half_ulp = f64::EPSILON * 0.5 * 2f64.powi(-34);
        assert_eq!(half_ulp, 6.462_348_535_570_529e-27);
        assert_eq!(half_ulp / FIDELITY_TOLERANCE, 6.462_348_535_570_529e-17);
        // Additive loses `x` entirely here, so neither encoding meets an
        // exact coefficient-error bound; the pair is not refused.
        assert!(!within_tolerance(
            (to.get(1) - (from.get(1) + (to.get(1) - from.get(1)))).abs(),
            FIDELITY_TOLERANCE,
            1.0
        ));
    }

    // Additive fidelity is measured, not automatic, and the refused pairs
    // are the ones that are refused. (Review round 4, R4.11: the rustdoc
    // listed `1.78e-307 -> 2.47e-314` as refused — it takes the compressed
    // form and reconstructs exactly — and said `Additive` was exact
    // whenever nothing overflows or cancels; `0.2 + (0.9 − 0.2)` is
    // `0.8999999999999999`, one ulp short, with neither.)
    #[test]
    fn additive_fidelity_is_measured_and_the_refused_examples_are_refused() {
        // Additive, one ulp short, with no overflow and no cancellation.
        let (from, to) = (GA3::scalar(0.2), GA3::scalar(0.9));
        let delta = StateDelta::between(
            &from,
            &to,
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        assert_eq!(delta.encoding, DeltaEncoding::Additive);
        let mut state = from;
        apply_delta(&mut state, &delta).expect("applicable");
        assert_eq!(
            state.scalar_part().to_bits(),
            0.899_999_999_999_999_9_f64.to_bits()
        );
        assert_eq!(
            to.scalar_part().to_bits() - state.scalar_part().to_bits(),
            1
        );

        // The former "refused" example: compressed, and exact.
        let (from, to) = (GA3::scalar(1.78e-307), GA3::scalar(2.47e-314));
        let delta = StateDelta::between(
            &from,
            &to,
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        assert_eq!(delta.encoding, DeltaEncoding::Compressed);
        let mut state = from;
        apply_delta(&mut state, &delta).expect("applicable");
        assert_eq!(state.scalar_part().to_bits(), to.scalar_part().to_bits());
        let additive = &(GA3::scalar(1.78e-307)) + &GA3::scalar(2.47e-314 - 1.78e-307);
        assert_eq!(
            to.scalar_part().to_bits() - additive.scalar_part().to_bits(),
            1
        );

        // A genuine refusal, and the rustdoc's example: the sign changes,
        // which a rescale cannot carry, and the additive form lands one
        // quantum outside the exact bound.
        let (from, to) = (f64::from_bits(1 << 54), -f64::from_bits(5_000_000_001));
        assert_eq!(
            StateDelta::between(
                &GA3::scalar(from),
                &GA3::scalar(to),
                VectorClock::new(),
                VectorClock::new(),
                Uuid::nil(),
            )
            .map(|_| ()),
            Err(DeltaApplyError::Unrepresentable)
        );
    }

    // The anchors of `FIDELITY_TOLERANCE`, as measured: an encoding that
    // lands exactly at the bound is accepted, one ulp more is refused;
    // `1e300 -> 1` lands 107 ulps of `1.0` away, `2.4e-14` relative, and
    // `1e300 -> 1e-5` 422 ulps of `1e-5`, `7.1e-14` — examples from this
    // probe set, not a bound in ulps. (Review round 4, R4.11: the nearest
    // rejection was stated as `1.6e-5`; round 5, R5.14: 107 was called
    // "the loosest case" — in two comments here and in the documents.)
    #[test]
    fn fidelity_anchors_are_as_stated() {
        let build = |from: f64, to: f64| {
            StateDelta::between(
                &v(from, 0.0, 0.0),
                &v(1.0, to, 0.0),
                VectorClock::new(),
                VectorClock::new(),
                Uuid::nil(),
            )
        };
        let at_the_bound =
            build(1e20, 1e-10).expect("a deviation exactly at the bound is accepted");
        assert_eq!(at_the_bound.encoding, DeltaEncoding::Compressed);
        assert_eq!(
            build(1e20, f64::from_bits(1e-10_f64.to_bits() + 1)).map(|_| ()),
            Err(DeltaApplyError::Unrepresentable),
            "one ulp more is refused"
        );
        let wide = StateDelta::between(
            &GA3::scalar(1e300),
            &GA3::scalar(1.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        assert_eq!(wide.encoding, DeltaEncoding::Compressed);
        let mut state = GA3::scalar(1e300);
        apply_delta(&mut state, &wide).expect("applicable");
        assert_eq!(state.scalar_part().to_bits() - 1.0_f64.to_bits(), 107);
        let probe = StateDelta::between(
            &GA3::scalar(1e300),
            &GA3::scalar(1e-5),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::nil(),
        )
        .expect("representable");
        let mut state = GA3::scalar(1e300);
        apply_delta(&mut state, &probe).expect("applicable");
        assert_eq!(probe.encoding, DeltaEncoding::Compressed);
        assert_eq!(state.scalar_part().to_bits() - 1e-5_f64.to_bits(), 422);
    }

    // A delta built by `between` never fails on the state it was computed
    // from — and can on any other. `between(0, MAX)` applied to `MAX`
    // overflows. (Review round 4, R4.12: "never fail here" was
    // unconditional.) Refusal is the right outcome: a `StateDelta` carries
    // no source state to check against.
    #[test]
    fn a_built_delta_may_fail_on_another_base() {
        let clocks = || (VectorClock::new(), VectorClock::new(), Uuid::nil());
        let (fc, tc, node) = clocks();
        let delta = StateDelta::between(&GA3::scalar(0.0), &GA3::scalar(f64::MAX), fc, tc, node)
            .expect("representable");
        let mut state = GA3::scalar(0.0);
        apply_delta(&mut state, &delta).expect("on its own base, never fails");
        assert_eq!(state.scalar_part().to_bits(), f64::MAX.to_bits());

        let mut other = GA3::scalar(f64::MAX);
        let before = bits(&other);
        assert_eq!(
            apply_delta(&mut other, &delta),
            Err(DeltaApplyError::NonFiniteResult)
        );
        assert_eq!(bits(&other), before);
    }

    // The tolerance test itself, exactly: `deviation <= tolerance * scale`
    // as a statement about the three binary64 numbers, not about the
    // rounded product. (Round 3, R3.5.)
    #[test]
    fn tolerance_is_not_rounded_up() {
        let scale = 2.470_328_229_7e-314;
        let one_quantum = f64::from_bits(1);
        // The bound is half a quantum; the rounded product is a whole one.
        assert_eq!(FIDELITY_TOLERANCE * scale, one_quantum);
        assert!(!within_tolerance(one_quantum, FIDELITY_TOLERANCE, scale));
        // At ordinary scales too: each deviation is above the exact bound
        // and at or below the rounded one.
        for (deviation, scale) in [
            (1.000_000_000_000_000_1e-24, 1e-14),
            (7.000_000_000_000_001e-10, 7.0),
            (1.000_000_000_000_000_1e-11, 0.1),
            (1.000_000_000_000_000_1e+298, 1e308),
        ] {
            assert!(
                deviation <= FIDELITY_TOLERANCE * scale,
                "the rounded bound admits {deviation:e}"
            );
            assert!(
                !within_tolerance(deviation, FIDELITY_TOLERANCE, scale),
                "{deviation:e} is outside the exact bound"
            );
        }
        // Exact equality is within; one bit more is not.
        assert!(within_tolerance(2.0, 0.5, 4.0));
        assert!(!within_tolerance(
            f64::from_bits(2.0f64.to_bits() + 1),
            0.5,
            4.0
        ));
        let (bound, scale) = (2f64.powi(-10), 2f64.powi(100));
        assert!(within_tolerance(2f64.powi(90), bound, scale));
        assert!(!within_tolerance(
            f64::from_bits(2f64.powi(90).to_bits() + 1),
            bound,
            scale
        ));
        // A bound below the smallest quantum bounds nothing but zero.
        assert!(!within_tolerance(one_quantum, 0.5, one_quantum));
        assert!(within_tolerance(0.0, 0.5, one_quantum));
        assert!(!within_tolerance(one_quantum, 1e-10, 0.0));
        assert!(within_tolerance(0.0, 1e-10, 0.0));
    }

    // Concrete selections, so a change in the rule is visible.
    #[test]
    fn between_selections() {
        let enc = |from: &GA3, to: &GA3| delta(from, to).encoding;
        // Both exact: additive wins the tie.
        assert_eq!(
            enc(&GA3::scalar(1.0), &GA3::scalar(2.0)),
            DeltaEncoding::Additive
        );
        assert_eq!(
            enc(&v(1.0, 2.0, 3.0), &v(2.0, 4.0, 6.0)),
            DeltaEncoding::Additive
        );
        // Additive exact, compressed a few ulps off.
        assert_eq!(
            enc(&GA3::scalar(1.0), &GA3::scalar(3.0)),
            DeltaEncoding::Additive
        );
        // Compressed not computable.
        assert_eq!(
            enc(&GA3::scalar(0.0), &GA3::scalar(2.0)),
            DeltaEncoding::Additive
        );
        assert_eq!(
            enc(&GA3::scalar(1e-9), &GA3::scalar(1e300)),
            DeltaEncoding::Additive
        );
        // Cancellation: additive reconstructs 0.0, compressed is within ulps.
        assert_eq!(
            enc(&GA3::scalar(1.0), &GA3::scalar(1e-20)),
            DeltaEncoding::Compressed
        );
        assert_eq!(
            enc(&v(1.0, 0.0, 0.0), &v(1e-17, 0.0, 0.0)),
            DeltaEncoding::Compressed
        );
        // Not a scalar multiple.
        assert_eq!(
            enc(&GA3::scalar(1.0), &GA3::scalar(-2.0)),
            DeltaEncoding::Additive
        );
        assert_eq!(
            enc(&v(1.0, 2.0, 3.0), &v(1.0, 2.0, 4.0)),
            DeltaEncoding::Additive
        );
        // Round 3, R3.10: additive reconstructs 135,795 ulps off — within
        // tolerance — and compressed two ulps off. The closer one.
        assert_eq!(
            enc(&GA3::scalar(1.0), &GA3::scalar(1e-6)),
            DeltaEncoding::Compressed
        );
    }

    #[test]
    fn compressed_transform_is_none_when_not_computable() {
        assert!(compressed_transform(&GA3::scalar(0.0), &GA3::scalar(2.0)).is_none());
        assert!(compressed_transform(&GA3::scalar(1.0), &GA3::scalar(0.0)).is_none());
        assert!(compressed_transform(&GA3::scalar(f64::NAN), &GA3::scalar(1.0)).is_none());
        // The factor must be a normal f64: exp(T) overflows, or underflows.
        assert!(compressed_transform(&GA3::scalar(1e-9), &GA3::scalar(1e300)).is_none());
        assert!(compressed_transform(&GA3::scalar(1e300), &GA3::scalar(1e-26)).is_none());
        assert!(compressed_transform(&GA3::scalar(1e300), &GA3::scalar(1e-20)).is_none());
        // Computable even where it is not the right encoding (to = -2 is not
        // a non-negative multiple of from); `between` decides.
        assert!(compressed_transform(&GA3::scalar(1.0), &GA3::scalar(-2.0)).is_some());
        // No absolute floor: a small `from` is as good as a large one.
        assert!(compressed_transform(&GA3::scalar(1e-11), &GA3::scalar(1e-20)).is_some());
        let exact = compressed_transform(&GA3::scalar(1.0), &GA3::scalar(2.0)).expect("computable");
        assert!((exact.scalar_part() - 2.0_f64.ln()).abs() < 1e-15);
    }

    // A hand-built compressed delta whose exponential does not exist is
    // refused — nothing is added to the state, and the state is untouched.
    #[test]
    fn apply_refuses_inapplicable_compressed_delta_without_mutating() {
        let delta = StateDelta::compressed(
            GA3::scalar(710.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        );
        assert_eq!(
            delta.check_transform(),
            Err(DeltaApplyError::CompressedExpFailed)
        );

        let mut state = GA3::scalar(1e-9);
        let before = bits(&state);
        assert_eq!(
            apply_delta(&mut state, &delta),
            Err(DeltaApplyError::CompressedExpFailed)
        );
        assert_eq!(bits(&state), before);
    }

    // Round 3, R3.11: a compressed delta rescales by `exp(t)` for a
    // SCALAR `t`. `exp(e1)` is `cosh(1) + sinh(1) e1`, whose geometric
    // product with `1` is `1.543 + 1.175 e1`: a change of grade, not a
    // rescale. `check_transform` accepted it — the scalar part is normal —
    // and with it `apply_delta`, and the store.
    #[test]
    fn compressed_delta_with_a_non_scalar_transform_is_refused() {
        use crate::storage::{GeometricStore, MemoryStore};
        // One tick of a fresh source, so the store's causal checks pass and
        // the arithmetic is what refuses it.
        let clocks = || {
            let node = Uuid::new_v4();
            let mut to = VectorClock::new();
            to.tick(node);
            (VectorClock::new(), to, node)
        };
        for transform in [v(1.0, 0.0, 0.0), GA3::scalar(0.5) + v(0.0, 0.0, 1e-300)] {
            let (fc, tc, node) = clocks();
            let delta = StateDelta::compressed(transform.clone(), fc, tc, node);
            assert_eq!(
                delta.check_transform(),
                Err(DeltaApplyError::CompressedExpFailed),
                "{transform:?}"
            );
            let mut state = GA3::scalar(1.0);
            let before = bits(&state);
            assert_eq!(
                apply_delta(&mut state, &delta),
                Err(DeltaApplyError::CompressedExpFailed)
            );
            assert_eq!(bits(&state), before);

            let (fc, tc, node) = clocks();
            let mut store = MemoryStore::new();
            store
                .save_snapshot(&GA3::scalar(1.0), &VectorClock::new())
                .unwrap();
            assert_eq!(
                store.append_operation(StateDelta::compressed(transform, fc, tc, node)),
                Err(DeltaApplyError::CompressedExpFailed)
            );
            assert_eq!(store.stats().operation_count, 0);
            assert_eq!(store.get_current_state(), Ok(Some(GA3::scalar(1.0))));
        }
    }

    // A finite exponential whose application overflows is refused too.
    #[test]
    fn apply_refuses_compressed_delta_with_non_finite_result() {
        let delta = StateDelta::compressed(
            GA3::scalar(709.0),
            VectorClock::new(),
            VectorClock::new(),
            Uuid::new_v4(),
        );
        assert_eq!(delta.check_transform(), Ok(()));
        let mut state = GA3::scalar(10.0);
        let before = bits(&state);
        assert_eq!(
            apply_delta(&mut state, &delta),
            Err(DeltaApplyError::NonFiniteResult)
        );
        assert_eq!(bits(&state), before);
    }

    #[test]
    fn check_transform_accepts_total_encodings() {
        let clocks = || (VectorClock::new(), VectorClock::new(), Uuid::new_v4());
        let (fc, tc, node) = clocks();
        assert_eq!(
            StateDelta::additive(GA3::scalar(f64::NAN), fc, tc, node).check_transform(),
            Ok(())
        );
        let (fc, tc, node) = clocks();
        assert_eq!(
            StateDelta::multiplicative(GA3::scalar(2.0), fc, tc, node).check_transform(),
            Ok(())
        );
        let (fc, tc, node) = clocks();
        assert_eq!(
            StateDelta::compressed(GA3::scalar(1.0), fc, tc, node).check_transform(),
            Ok(())
        );
    }

    #[test]
    fn test_delta_encoding_equality() {
        assert_eq!(DeltaEncoding::Additive, DeltaEncoding::Additive);
        assert_ne!(DeltaEncoding::Additive, DeltaEncoding::Multiplicative);
    }
}
