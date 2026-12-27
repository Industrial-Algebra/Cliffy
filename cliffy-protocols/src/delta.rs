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
use uuid::Uuid;

/// A state delta representing the transformation between two states.
///
/// Deltas can be represented in different forms for efficiency:
/// - `Additive`: Simple difference (to - from)
/// - `Multiplicative`: Versor/rotor transformation (never selected by
///   [`StateDelta::between`])
/// - `Compressed`: log-space rescale, for pairs where the difference
///   cancels — same serialized size as `Additive`, a few ulp through
///   log/exp
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateDelta {
    /// The delta transformation
    #[serde(with = "serde_ga3")]
    pub transform: GA3,
    /// Type of delta encoding
    pub encoding: DeltaEncoding,
    /// Source state clock (for causal ordering)
    pub from_clock: VectorClock,
    /// Target state clock
    pub to_clock: VectorClock,
    /// Node that computed this delta
    pub source_node: Uuid,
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
    /// A pure rescale: faithful only when `to` is a non-negative scalar
    /// multiple of `from`, to within a few ulps through the log/exp round
    /// trip (never bit-exact in general: `1 -> 1e-20` reconstructs five
    /// ulps off). It has the SAME serialized size as `Additive` (one GA3).
    /// It is kept for parity with tsukoshi's `DeltaEncoding`, and
    /// [`StateDelta::between`] selects it only where the additive form
    /// cancels — `1e-11 -> 1e-20` — and this form reconstructs the target.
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
    /// The result may be inapplicable to every state ([`apply_delta`]
    /// refuses it rather than substituting another operation: the factor
    /// `exp(transform)` must be a normal, finite scalar). Prefer
    /// [`StateDelta::between`], which selects this encoding only where it
    /// reconstructs the target.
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
    /// target's largest coefficient. Both candidates are tried while the
    /// two states are in hand:
    ///
    /// - `Additive` is exact whenever `to - from` does not overflow and
    ///   `from + (to - from)` does not cancel, and is chosen then.
    /// - Under cancellation it loses the target entirely — the additive
    ///   delta of `1.0 -> 1e-20` is `-1.0`, which reconstructs `0.0`.
    /// - `Compressed` is a pure rescale, so it is faithful exactly when
    ///   `to` is a scalar multiple of `from`, to a few ulps; it is chosen
    ///   only when the additive form does not reconstruct.
    /// - Neither does when the transition changes direction under
    ///   cancellation (`(1, 1) -> (1e-20, 0)`), overflows (`MAX -> -MAX`),
    ///   or needs a factor too small to be an `f64` (`1e300 -> 1e-26`).
    ///   Those pairs are refused — a delta is never emitted that
    ///   reconstructs something else.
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
        let tolerance = FIDELITY_TOLERANCE * max_abs(to);
        let additive = to - from;
        if all_finite(&additive) && deviation(&(from + &additive), to) <= tolerance {
            return Ok(Self::additive(additive, from_clock, to_clock, source_node));
        }
        match compressed_reconstruction(from, to) {
            Some((transform, reconstructed)) if deviation(&reconstructed, to) <= tolerance => Ok(
                Self::compressed(transform, from_clock, to_clock, source_node),
            ),
            _ => Err(DeltaApplyError::Unrepresentable),
        }
    }

    /// Check that this delta's transform is applicable to any state: the
    /// state-independent part of [`apply_delta`]'s contract. A compressed
    /// transform must have a usable exponential — finite, and a normal
    /// scalar, so that it is a factor without loss. `exp(-750)` is `0.0`
    /// in `f64` and `exp(-745)` a two-bit subnormal; applying either
    /// silently rescaled a state to `0.0` or to a quarter of its value.
    ///
    /// # Errors
    ///
    /// [`DeltaApplyError::CompressedExpFailed`] for a compressed delta whose
    /// exponential is not a usable factor.
    pub fn check_transform(&self) -> Result<(), DeltaApplyError> {
        if self.encoding == DeltaEncoding::Compressed && !compressed_factor(&self.transform) {
            return Err(DeltaApplyError::CompressedExpFailed);
        }
        Ok(())
    }

    /// Get the approximate size of this delta in bytes (for bandwidth estimation).
    #[must_use]
    pub const fn estimated_size(&self) -> usize {
        // 8 coefficients * 8 bytes each + overhead
        8 * 8 + 32
    }

    /// Check if this delta is causally applicable to a state with the given clock.
    #[must_use]
    pub fn is_applicable_to(&self, state_clock: &VectorClock) -> bool {
        // Delta is applicable if state_clock >= from_clock
        self.from_clock.happens_before(state_clock) || self.from_clock == *state_clock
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
/// reconstructing it. The anchors, measured: an encoding that works lands
/// within ~1e-15
/// relative (a few ulp through log/exp); the loosest accepted case seen is
/// `1e300 -> 1` at 2.4e-14 (107 ulp of 1.0); the nearest rejected case is
/// 1.6e-5. 1e-10 sits four decades above the worst acceptance and five
/// below the nearest rejection.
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

/// Whether `exp(transform)` is a factor that can be applied without loss:
/// it exists, every coefficient is finite, none is subnormal, and the
/// scalar part is a normal number — the one that underflows to `0.0` for a
/// large negative transform.
fn compressed_factor(transform: &GA3) -> bool {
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

fn all_finite(mv: &GA3) -> bool {
    (0..8).all(|index| mv.get(index).is_finite())
}

/// A delta that could not be built, or not applied. The state is left
/// untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaApplyError {
    /// A compressed (log-space) transform whose exponential is not a usable
    /// factor: amari-core reports non-convergence or a non-finite result
    /// (the scalar `710` overflows), or it underflows — `exp(-750)` is
    /// `0.0` in `f64`, `exp(-745)` a two-bit subnormal. Adding the payload
    /// to the state instead is not any delta semantics, so the delta is
    /// refused rather than reinterpreted.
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
}

impl std::fmt::Display for DeltaApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CompressedExpFailed => {
                write!(f, "compressed delta has no usable exponential")
            }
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
/// no fallback to another operation. Deltas from [`StateDelta::between`]
/// never fail here.
///
/// # Errors
///
/// [`DeltaApplyError::CompressedExpFailed`] when `exp(transform)` of a
/// compressed delta is not a usable factor, or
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
            // 107 ulp off — the loosest accepted case; within tolerance.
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
                    all_finite(&state) && err <= FIDELITY_TOLERANCE * scale,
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

        let delta = StateDelta::additive(GA3::scalar(1.0), from_clock.clone(), to_clock, node);

        // Delta should be applicable to state with from_clock
        assert!(delta.is_applicable_to(&from_clock));

        // Delta should be applicable to state with higher clock
        let mut higher_clock = from_clock.clone();
        higher_clock.tick(node);
        assert!(delta.is_applicable_to(&higher_clock));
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
        ];
        for (from, to) in &pairs {
            let delta = delta(from, to);
            let mut state = from.clone();
            apply_delta(&mut state, &delta).expect("a delta from `between` is always applicable");
            let additive = from + &(to - from);
            let compressed_best = (from.coefficient_norm() >= 1e-10)
                .then(|| {
                    let log_ratio = (to.coefficient_norm() / from.coefficient_norm()).ln();
                    GA3::scalar(log_ratio)
                        .exp()
                        .ok()
                        .map(|exp| deviation(&exp.geometric_product(from), to))
                })
                .flatten();
            let mut floor = deviation(&additive, to);
            if let Some(d) = compressed_best {
                floor = floor.min(d);
            }
            let got = deviation(&state, to);
            assert!(
                got <= floor,
                "{from:?} -> {to:?} via {:?}: deviation {got} > best {floor}",
                delta.encoding
            );
            match delta.encoding {
                DeltaEncoding::Additive => assert_eq!(got, deviation(&additive, to)),
                DeltaEncoding::Compressed => {
                    let compressed =
                        compressed_best.expect("compressed is only chosen when computable");
                    assert!(
                        compressed < deviation(&additive, to),
                        "compressed must be strictly better"
                    );
                    assert_eq!(got, compressed);
                }
                DeltaEncoding::Multiplicative => {
                    panic!("`between` never emits multiplicative deltas")
                }
            }
        }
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
