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
//! - **Compression**: Represent deltas in log space for smaller payloads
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
/// - `Multiplicative`: Versor/rotor transformation
/// - `Compressed`: Log-space representation for smaller payloads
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
    /// Multiplicative (sandwich) delta: result = delta * state * reverse(delta)
    Multiplicative,
    /// Compressed log-space: result = exp(delta) * state, where `delta` is
    /// the scalar `ln(‖to‖ / ‖from‖)`.
    ///
    /// Only ever exact when `to` is a non-negative scalar multiple of
    /// `from`. It has the SAME serialized size as `Additive` (one GA3); it
    /// is kept for parity with tsukoshi's `DeltaEncoding`, and
    /// [`StateDelta::between`] selects it only when it reproduces the
    /// target bit-for-bit.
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
    /// refuses it rather than substituting another operation). Prefer
    /// [`StateDelta::between`], which never selects this encoding unless it
    /// is exact.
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

    /// The delta from `from` to `to`, with its encoding chosen while both
    /// states are in hand: the one that reconstructs `to` more faithfully.
    ///
    /// Fidelity is the largest coefficient-wise deviation of the
    /// reconstructed state from `to`. `Additive` wins ties — it is the
    /// total, simpler form. In practice:
    ///
    /// - `Additive` is exact whenever `to - from` is representable and
    ///   `from + (to - from)` does not round (by Sterbenz, whenever the two
    ///   are within a factor of two), and is chosen then.
    /// - It can also lose everything: under cancellation the additive delta
    ///   of `1.0 -> 1e-20` is `-1.0`, which reconstructs `0.0`.
    /// - `Compressed` is near-exact whenever `to` is a non-negative scalar
    ///   multiple of `from` (a few ulps through the log/exp round trip; exact
    ///   for `1.0 -> 2.0`), and is chosen only where it beats the additive
    ///   form — the cancellation cases.
    ///
    /// A delta built here is always applicable ([`apply_delta`] cannot fail
    /// on it).
    #[must_use]
    pub fn between(
        from: &GA3,
        to: &GA3,
        from_clock: VectorClock,
        to_clock: VectorClock,
        source_node: Uuid,
    ) -> Self {
        let additive = to - from;
        let additive_deviation = deviation(&(from + &additive), to);
        match compressed_reconstruction(from, to) {
            Some((transform, reconstructed))
                if deviation(&reconstructed, to) < additive_deviation =>
            {
                Self::compressed(transform, from_clock, to_clock, source_node)
            }
            _ => Self::additive(additive, from_clock, to_clock, source_node),
        }
    }

    /// Check that this delta's transform is applicable to any state: the
    /// state-independent part of [`apply_delta`]'s contract. A compressed
    /// transform must have a finite exponential.
    ///
    /// # Errors
    /// [`DeltaApplyError::CompressedExpFailed`] for a compressed delta
    /// whose exponential does not exist.
    pub fn check_transform(&self) -> Result<(), DeltaApplyError> {
        if self.encoding == DeltaEncoding::Compressed {
            let exp = self
                .transform
                .exp()
                .map_err(|_| DeltaApplyError::CompressedExpFailed)?;
            if !all_finite(&exp) {
                return Err(DeltaApplyError::NonFiniteResult);
            }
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

/// Compute the delta between two states.
///
/// Returns an additive delta by default. Use `compute_delta_compressed`
/// for log-space representation.
#[must_use]
pub fn compute_delta(from: &GA3, to: &GA3) -> GA3 {
    to - from
}

/// The compressed (log-space) transform taking `from` towards `to`, when
/// that form is computable.
///
/// `Some` only if `‖from‖ >= 1e-10` (a conservative gate, as before), the
/// scalar `ln(‖to‖ / ‖from‖)` is finite, and `exp(transform) * from` is
/// finite. Whether this is the right encoding for the pair is
/// [`StateDelta::between`]'s decision — it compares the two reconstructions.
#[must_use]
pub fn compressed_transform(from: &GA3, to: &GA3) -> Option<GA3> {
    compressed_reconstruction(from, to).map(|(transform, _)| transform)
}

/// The compressed transform, with what it reconstructs, when computable.
fn compressed_reconstruction(from: &GA3, to: &GA3) -> Option<(GA3, GA3)> {
    let from_mag = from.coefficient_norm();
    if !from_mag.is_finite() || from_mag < 1e-10 {
        // Below the gate — or not finite.
        return None;
    }
    let log_ratio = (to.coefficient_norm() / from_mag).ln();
    if !log_ratio.is_finite() {
        return None;
    }
    let transform = GA3::scalar(log_ratio);
    let reconstructed = transform.exp().ok()?.geometric_product(from);
    all_finite(&reconstructed).then_some((transform, reconstructed))
}

/// Largest coefficient-wise deviation of `reconstruction` from `to`.
/// Zero exactly when they agree (the sign of a zero aside); a NaN
/// deviation never compares less than a finite one, so a non-finite
/// reconstruction can only lose.
fn deviation(reconstruction: &GA3, to: &GA3) -> f64 {
    (0..8)
        .map(|index| (reconstruction.get(index) - to.get(index)).abs())
        .fold(0.0, f64::max)
}

fn all_finite(mv: &GA3) -> bool {
    (0..8).all(|index| mv.get(index).is_finite())
}

/// A delta that could not be applied. The state is left untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaApplyError {
    /// A compressed (log-space) transform whose exponential does not exist
    /// as a finite multivector — amari-core reports non-convergence or a
    /// non-finite result (the scalar `710` overflows). Adding the payload
    /// to the state instead is not any delta semantics, so the delta is
    /// refused rather than reinterpreted.
    CompressedExpFailed,
    /// Applying the delta produced a non-finite state.
    NonFiniteResult,
}

impl std::fmt::Display for DeltaApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CompressedExpFailed => write!(f, "compressed delta has no finite exponential"),
            Self::NonFiniteResult => write!(f, "delta application produced a non-finite state"),
        }
    }
}

impl std::error::Error for DeltaApplyError {}

/// Apply a delta to a state, modifying it in place.
///
/// Returns [`DeltaApplyError`] and leaves `state` untouched when the delta
/// cannot be applied. `Additive` and `Multiplicative` deltas are total (a
/// non-finite input propagates, as before). A `Compressed` delta is applied
/// only if `exp(transform)` exists and the result is finite; there is no
/// fallback to another operation. Deltas from [`StateDelta::between`] never
/// fail here.
///
/// # Errors
/// [`DeltaApplyError::CompressedExpFailed`] when `exp(transform)` of a
/// compressed delta does not exist, or [`DeltaApplyError::NonFiniteResult`]
/// when it exists but the result is not finite. `state` is unchanged
/// either way.
pub fn apply_delta(state: &mut GA3, delta: &StateDelta) -> Result<(), DeltaApplyError> {
    delta.check_transform()?;
    match delta.encoding {
        DeltaEncoding::Additive => {
            *state = &*state + &delta.transform;
        }
        DeltaEncoding::Multiplicative => {
            // Sandwich product: delta * state * reverse(delta)
            let rev = delta.transform.reverse();
            *state = delta
                .transform
                .geometric_product(state)
                .geometric_product(&rev);
        }
        DeltaEncoding::Compressed => {
            // Exponential application: exp(delta) * state. Fallible in
            // amari-core 0.25 (CORE-03/04); `check_transform` has already
            // established the exponential is finite.
            let exp_delta = delta
                .transform
                .exp()
                .map_err(|_| DeltaApplyError::CompressedExpFailed)?;
            let next = exp_delta.geometric_product(state);
            if !all_finite(&next) {
                return Err(DeltaApplyError::NonFiniteResult);
            }
            *state = next;
        }
    }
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
            (GA3::scalar(1e-9), GA3::scalar(710.0f64.exp() * 1e-9)),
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
        assert!(compressed_transform(&GA3::scalar(1e-9), &GA3::scalar(1e300)).is_none());
        assert!(compressed_transform(&GA3::scalar(1.0), &GA3::scalar(0.0)).is_none());
        assert!(compressed_transform(&GA3::scalar(f64::NAN), &GA3::scalar(1.0)).is_none());
        // Computable even where it is not the right encoding (to = -2 is not
        // a non-negative multiple of from); `between` decides.
        assert!(compressed_transform(&GA3::scalar(1.0), &GA3::scalar(-2.0)).is_some());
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
