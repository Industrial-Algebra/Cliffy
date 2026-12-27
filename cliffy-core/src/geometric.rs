// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Geometric algebra helpers
//!
//! This module provides the bridge between user-facing types (`i32`, `f64`, `String`, `Vec<T>`)
//! and the internal geometric algebra representation (GA3 multivectors).
//!
//! Users don't need to understand geometric algebra to use Cliffy - these conversions
//! happen automatically behind the scenes.

use amari_core::Multivector;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// 3D Euclidean geometric algebra Cl(3,0)
///
/// This is the default algebra used for UI state in Cliffy.
/// Coefficient order is amari-core's canonical grade-then-index layout:
/// `[1, e1, e2, e12, e3, e13, e23, e123]` — note e12 precedes e3.
pub type GA3 = Multivector<3, 0, 0>;

/// Number of coefficients in a GA3 multivector.
const GA3_COEFFICIENTS: usize = 8;

/// Scale a multivector to unit coefficient norm. The NORM is computed
/// without overflow or underflow, across the whole `f64` range.
///
/// Returns `None` for the exact zero element and for any element with a
/// non-finite coefficient — neither has a unit scaling. Callers state
/// their own policy for `None` (leave unchanged, identity, zero).
///
/// # What is and is not guaranteed
///
/// - Range safety is about the norm. The largest coefficient becomes
///   exactly `±1` and no coefficient overflows; a coefficient smaller
///   than the largest by more than the `f64` range has no representable
///   value on the unit element and rounds to `0` — `(MAX, 5e-324, 1e-300)`
///   gives exactly `e1`, which is its correctly rounded unit vector.
/// - The result's coefficient norm is within a few ulps of `1`, not
///   exactly `1`: over 200,000 deterministic probes with integer
///   coefficients in `0..100`, 9 deviated by more than `f64::EPSILON`
///   and none by more than `2 * f64::EPSILON` (round 2, R2.17).
///
/// amari-core 0.25 removed `Multivector::normalize` (CORE-07: it divided
/// by the indefinite metric norm and pruned at a scale-dependent `1e-14`).
/// This replacement normalizes by the signature-independent coefficient
/// norm in two steps: divide by the largest-magnitude coefficient — so
/// the largest becomes exactly `±1` and nothing overflows — then divide
/// by that bounded element's norm, which lies in `[1, 2√2]`.
/// The one-step form `mv * (1.0 / mv.coefficient_norm())` is not safe: the
/// reciprocal overflows for the smallest subnormals (`1.0 / 5e-324` is
/// `inf`, so the result is NaN/inf) and the norm itself overflows for
/// coefficients near `f64::MAX` (so the result is zero).
#[must_use]
pub fn unit_coefficient_norm(mv: &GA3) -> Option<GA3> {
    let mut coefficients = Vec::with_capacity(GA3_COEFFICIENTS);
    let mut largest = 0.0_f64;
    for index in 0..GA3_COEFFICIENTS {
        let value = mv.get(index);
        if !value.is_finite() {
            return None;
        }
        largest = largest.max(value.abs());
        coefficients.push(value);
    }
    if largest == 0.0 {
        return None;
    }
    let bounded = GA3::from_coefficients(coefficients.iter().map(|c| c / largest).collect());
    let norm = bounded.coefficient_norm();
    // Divide, never multiply by a reciprocal: `0.75 * (1 / 1.25)` rounds
    // away from the exact `0.6` that `0.75 / 1.25` gives.
    Some(&bounded / norm)
}

/// Convert a value into its geometric representation
///
/// This trait is implemented for common types, allowing them to be
/// stored as GA3 multivectors internally while presenting a familiar
/// API to users.
pub trait IntoGeometric {
    /// Convert self into a GA3 multivector
    fn into_geometric(self) -> GA3;
}

/// Convert from a geometric representation back to a value
///
/// This is the inverse of `IntoGeometric`.
pub trait FromGeometric: Sized {
    /// Attempt to convert a GA3 multivector back to Self
    fn from_geometric(mv: &GA3) -> Self;
}

// ============================================================================
// Numeric types - stored as scalar (grade 0)
// ============================================================================

impl IntoGeometric for i32 {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(f64::from(self))
    }
}

impl FromGeometric for i32 {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0) as Self
    }
}

impl IntoGeometric for i64 {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(self as f64)
    }
}

impl FromGeometric for i64 {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0) as Self
    }
}

impl IntoGeometric for f32 {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(f64::from(self))
    }
}

impl FromGeometric for f32 {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0) as Self
    }
}

impl IntoGeometric for f64 {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(self)
    }
}

impl FromGeometric for f64 {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0)
    }
}

impl IntoGeometric for usize {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(self as f64)
    }
}

impl FromGeometric for usize {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0) as Self
    }
}

// ============================================================================
// Boolean - stored as scalar (0.0 = false, 1.0 = true)
// ============================================================================

impl IntoGeometric for bool {
    fn into_geometric(self) -> GA3 {
        GA3::scalar(if self { 1.0 } else { 0.0 })
    }
}

impl FromGeometric for bool {
    fn from_geometric(mv: &GA3) -> Self {
        mv.get(0) > 0.5
    }
}

// ============================================================================
// String - stored as hash in scalar + length in e1
// ============================================================================

impl IntoGeometric for String {
    fn into_geometric(self) -> GA3 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        let hash = hasher.finish();

        // Store hash as scalar, length as e1 component
        let coeffs: Vec<f64> = (0..8)
            .map(|i| {
                if i == 0 {
                    (hash as f64) / (u64::MAX as f64)
                } else if i == 1 {
                    self.len() as f64
                } else {
                    0.0
                }
            })
            .collect();
        GA3::from_coefficients(coeffs)
    }
}

impl FromGeometric for String {
    fn from_geometric(mv: &GA3) -> Self {
        // We can't reconstruct the string from its hash
        // Return a placeholder - in practice, the original string is cached
        format!("[hash:{:.4}]", mv.get(0))
    }
}

// ============================================================================
// Option<T> - None is zero, Some(x) is x + 1.0 in e3 component
// ============================================================================

impl<T: IntoGeometric> IntoGeometric for Option<T> {
    fn into_geometric(self) -> GA3 {
        match self {
            None => GA3::zero(),
            Some(value) => {
                let inner = value.into_geometric();
                // Add 1.0 to e3 component (index 4) to mark as Some
                let mut coeffs: Vec<f64> = inner.as_slice().to_vec();
                if let Some(e3) = coeffs.get_mut(4) {
                    *e3 = 1.0;
                }
                GA3::from_coefficients(coeffs)
            }
        }
    }
}

impl<T: FromGeometric + Default> FromGeometric for Option<T> {
    fn from_geometric(mv: &GA3) -> Self {
        // Check e3 component (index 4) for Some marker; a near-zero
        // multivector decodes as None, anything else as Some.
        if mv.get(4) > 0.5 || mv.coefficient_norm() >= 1e-10 {
            Some(T::from_geometric(mv))
        } else {
            None
        }
    }
}

// ============================================================================
// Vec<T> - stored as length in scalar, hash in e1
// ============================================================================

impl<T: Hash> IntoGeometric for Vec<T> {
    fn into_geometric(self) -> GA3 {
        let len = self.len();
        let mut hasher = DefaultHasher::new();
        for item in &self {
            item.hash(&mut hasher);
        }
        let hash = hasher.finish();

        let coeffs: Vec<f64> = (0..8)
            .map(|i| {
                if i == 0 {
                    len as f64
                } else if i == 1 {
                    (hash as f64) / (u64::MAX as f64)
                } else {
                    0.0
                }
            })
            .collect();
        GA3::from_coefficients(coeffs)
    }
}

// Note: Vec<T> can't be reconstructed from geometric form without caching
// The cache is managed by the Behavior type

// ============================================================================
// Unit type
// ============================================================================

impl IntoGeometric for () {
    fn into_geometric(self) -> GA3 {
        GA3::zero()
    }
}

impl FromGeometric for () {
    fn from_geometric(_mv: &GA3) -> Self {}
}

// ============================================================================
// Tuples - stored by combining component geometric representations
// ============================================================================

impl<A: IntoGeometric, B: IntoGeometric> IntoGeometric for (A, B) {
    fn into_geometric(self) -> GA3 {
        // Combine both components into a single multivector
        // Use different grade components to avoid collision
        let a_mv = self.0.into_geometric();
        let b_mv = self.1.into_geometric();

        // Store A's scalar in grade 0, B's scalar in the e1 blade.
        // Coefficient order is amari-core's canonical grade-then-index
        // `[1, e1, e2, e12, e3, e13, e23, e123]`: A's e1 goes to e2
        // (index 2), B's e1 to e3 (index 4). Index 3 is e12 and stays
        // empty — an earlier revision wrote B there under a "e3"
        // comment (agreement-oracle bug caught by the Thue discovery
        // probe, whose documented order is the real one).
        // This is a simplified encoding - works for scalar-like types
        // (missing coefficients read as 0.0 = absent blade)
        let coeffs = vec![
            a_mv.get(0), // A in scalar
            b_mv.get(0), // B in e1
            a_mv.get(1), // A's e1 in e2
            0.0,         // e12: empty
            b_mv.get(1), // B's e1 in e3
            0.0,
            0.0,
            0.0,
        ];

        GA3::from_coefficients(coeffs)
    }
}

impl<A: FromGeometric, B: FromGeometric> FromGeometric for (A, B) {
    fn from_geometric(mv: &GA3) -> Self {
        // Reconstruct A from scalar + e2
        let a_coeffs: Vec<f64> = vec![mv.get(0), mv.get(2), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let a_mv = GA3::from_coefficients(a_coeffs);

        // Reconstruct B from the e1 and e3 blades (indices 1 and 4 in
        // amari-core's grade-then-index order; index 3 is e12).
        let b_coeffs: Vec<f64> = vec![mv.get(1), mv.get(4), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let b_mv = GA3::from_coefficients(b_coeffs);

        (A::from_geometric(&a_mv), B::from_geometric(&b_mv))
    }
}

// ============================================================================
// GA3 itself (identity conversion)
// ============================================================================

impl IntoGeometric for GA3 {
    fn into_geometric(self) -> GA3 {
        self
    }
}

impl FromGeometric for GA3 {
    fn from_geometric(mv: &GA3) -> Self {
        mv.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(mv: &GA3) -> Option<Vec<f64>> {
        unit_coefficient_norm(mv).map(|u| (0..8).map(|i| u.get(i)).collect())
    }

    fn all_bits(values: &[f64]) -> Vec<u64> {
        values.iter().map(|v| v.to_bits()).collect()
    }

    #[test]
    fn test_unit_coefficient_norm_extremes() {
        let e2 = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let tiniest = f64::from_bits(1);
        // Smallest subnormal: exact e2, not NaN/inf.
        let got = unit(&GA3::from_coefficients(vec![
            0.0, 0.0, tiniest, 0.0, 0.0, 0.0, 0.0, 0.0,
        ]))
        .unwrap();
        assert_eq!(all_bits(&got), all_bits(&e2));
        // Largest finite: (1/sqrt2, 1/sqrt2, 0) across two grades, not zero.
        let big = unit(&GA3::from_coefficients(vec![
            0.0,
            f64::MAX,
            0.0,
            f64::MAX,
            0.0,
            0.0,
            0.0,
            0.0,
        ]))
        .unwrap();
        assert_eq!(big[1].to_bits(), big[3].to_bits());
        assert!((big[1] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-15);
        assert!((big[1] * big[1] + big[3] * big[3] - 1.0).abs() < 1e-15);
        // An ordinary vector: the correctly rounded unit vector.
        let v = unit(&GA3::from_coefficients(vec![
            0.0, 3.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ]))
        .unwrap();
        assert_eq!(
            all_bits(&v),
            all_bits(&[0.0, 0.6, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0])
        );
    }

    // Range safety is about the NORM. `(MAX, 5e-324, 1e-300)`: the two
    // small coefficients have no representable value on the unit element
    // (`5e-324 / MAX` is far below the smallest subnormal) and round to 0,
    // which is the correctly rounded unit vector — exactly `e1`. The old
    // wording, "nothing overflows or underflows", claimed more than this.
    // (Round 2, R2.17.)
    #[test]
    fn test_unit_coefficient_norm_unrepresentable_components_round_to_zero() {
        let got = unit(&GA3::from_coefficients(vec![
            0.0,
            f64::MAX,
            f64::from_bits(1),
            0.0,
            1e-300,
            0.0,
            0.0,
            0.0,
        ]))
        .unwrap();
        assert_eq!(
            all_bits(&got),
            all_bits(&[0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        );
    }

    // Accuracy is a few ulps, not exact. This element's unit scaling has
    // coefficient norm `1.0000000000000004` — 2 ulps above 1. (Round 2,
    // R2.17.)
    #[test]
    fn test_unit_coefficient_norm_accuracy_is_a_few_ulps() {
        let worst_case = [98.0, 89.0, 58.0, 84.0, 80.0, 58.0, 18.0, 37.0];
        let u = unit_coefficient_norm(&GA3::from_coefficients(worst_case.to_vec())).unwrap();
        assert!((u.coefficient_norm() - 1.0).abs() <= 2.0 * f64::EPSILON);

        // The reviewer's deterministic stress (review round 2): 200,000
        // eight-coefficient probes, integer coefficients in `0..100`.
        // Measured: 9 above one epsilon, none above two.
        let mut seed = 3_u64;
        let mut worst = 0.0_f64;
        let mut above_one_epsilon = 0;
        for _ in 0..200_000 {
            let coefficients: Vec<f64> = (0..8)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    ((seed >> 32) % 100) as f64
                })
                .collect();
            let Some(u) = unit_coefficient_norm(&GA3::from_coefficients(coefficients)) else {
                continue; // the all-zero probe
            };
            let deviation = (u.coefficient_norm() - 1.0).abs() / f64::EPSILON;
            if deviation > 1.0 {
                above_one_epsilon += 1;
            }
            worst = worst.max(deviation);
        }
        assert!(
            worst <= 2.0,
            "worst deviation {worst} epsilons over 200,000 probes"
        );
        assert_eq!(above_one_epsilon, 9);
    }

    #[test]
    fn test_unit_coefficient_norm_zero_and_non_finite_are_none() {
        assert!(unit_coefficient_norm(&GA3::zero()).is_none());
        assert!(unit_coefficient_norm(&GA3::from_coefficients(vec![-0.0; 8])).is_none());
        assert!(unit_coefficient_norm(&GA3::scalar(f64::NAN)).is_none());
        assert!(unit_coefficient_norm(&GA3::scalar(f64::INFINITY)).is_none());
    }

    #[test]
    fn test_unit_coefficient_norm_is_unit_on_every_grade() {
        // scalar + e12 + e123: all grades take part in the coefficient norm.
        let mv = GA3::from_coefficients(vec![1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0]);
        let u = unit_coefficient_norm(&mv).unwrap();
        assert!((u.coefficient_norm() - 1.0).abs() < 1e-15);
        let scale = 1.0 / 14.0_f64.sqrt();
        for (i, expected) in [(0, 1.0), (3, 2.0), (7, 3.0)] {
            assert!((u.get(i) - expected * scale).abs() < 1e-15, "slot {i}");
        }
    }

    #[test]
    fn test_i32_roundtrip() {
        let value = 42i32;
        let mv = value.into_geometric();
        let back = i32::from_geometric(&mv);
        assert_eq!(value, back);
    }

    #[test]
    fn test_f64_roundtrip() {
        let value = std::f64::consts::PI;
        let mv = value.into_geometric();
        let back = f64::from_geometric(&mv);
        assert!((value - back).abs() < 1e-10);
    }

    #[test]
    fn test_bool_roundtrip() {
        assert!(bool::from_geometric(&true.into_geometric()));
        assert!(!bool::from_geometric(&false.into_geometric()));
    }

    #[test]
    fn test_option_some() {
        let value = Some(42i32);
        let mv = value.into_geometric();
        let back: Option<i32> = Option::from_geometric(&mv);
        assert_eq!(back, Some(42));
    }

    #[test]
    fn test_option_none() {
        let value: Option<i32> = None;
        let mv = value.into_geometric();
        let back: Option<i32> = Option::from_geometric(&mv);
        assert_eq!(back, None);
    }
}
