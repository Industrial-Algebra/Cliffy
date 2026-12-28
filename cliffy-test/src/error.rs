// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Geometric error types for test failures
//!
//! When tests fail, they provide geometric information about the failure:
//! - Distance from expected manifold
//! - Gradient pointing toward valid states
//! - Projected correction to nearest valid state

use crate::{vector, GA3};
use serde::{Deserialize, Serialize};

/// Geometric error information for test failures
///
/// Unlike boolean test failures, geometric errors tell you:
/// 1. How far the state is from being valid (distance)
/// 2. Which direction to move to become valid (gradient)
/// 3. What the nearest valid state would be (correction)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeometricError {
    /// Distance from expected manifold (scalar)
    pub distance: f64,

    /// Gradient pointing toward valid states
    ///
    /// This is the direction of steepest descent toward the manifold.
    /// Stored as coefficients [e1, e2, e3] for the vector part.
    pub gradient: [f64; 3],

    /// Projected correction to nearest valid state
    ///
    /// If you add this to the invalid state, you get the nearest valid state.
    /// The full multivector's coefficients in GA3 basis order —
    /// `[s, e1, e2, e12, e3, e13, e23, e123]`, the layout points are given
    /// in and [`Self::correction_as_ga3`] reads.
    pub correction: [f64; 8],

    /// Human-readable description of the error
    pub description: String,
}

impl GeometricError {
    /// Create a new geometric error
    pub fn new(distance: f64, description: impl Into<String>) -> Self {
        Self {
            distance,
            gradient: [0.0; 3],
            correction: [0.0; 8],
            description: description.into(),
        }
    }

    /// Create error with gradient information
    #[must_use]
    pub const fn with_gradient(mut self, gradient: [f64; 3]) -> Self {
        self.gradient = gradient;
        self
    }

    /// Create error with correction information
    #[must_use]
    pub const fn with_correction(mut self, correction: [f64; 8]) -> Self {
        self.correction = correction;
        self
    }

    /// Create error from a GA3 multivector representing the error
    ///
    /// Note: In GA3, basis blade indices use binary representation:
    /// - 0 = scalar, 1 = e1, 2 = e2, 3 = e12, 4 = e3, 5 = e13, 6 = e23, 7 = e123
    pub fn from_multivector(error_mv: &GA3, description: impl Into<String>) -> Self {
        Self {
            distance: error_mv.coefficient_norm(),
            gradient: [
                error_mv.get(1), // e1 (0b001)
                error_mv.get(2), // e2 (0b010)
                error_mv.get(4), // e3 (0b100)
            ],
            // Basis order, the one `correction_as_ga3` reads. (`e3` used
            // to be stored before the bivectors: review round 5, R5.7.)
            correction: std::array::from_fn(|i| error_mv.get(i)),
            description: description.into(),
        }
    }

    /// Check if this error is within tolerance
    #[must_use]
    pub fn is_within_tolerance(&self, epsilon: f64) -> bool {
        self.distance < epsilon
    }

    /// Get the gradient as a GA3 vector
    #[must_use]
    pub fn gradient_as_ga3(&self) -> GA3 {
        vector(self.gradient[0], self.gradient[1], self.gradient[2])
    }

    /// Get the correction as a GA3 multivector
    #[must_use]
    pub fn correction_as_ga3(&self) -> GA3 {
        GA3::from_coefficients(self.correction.to_vec())
    }
}

impl std::fmt::Display for GeometricError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GeometricError {{ distance: {:.6}, description: \"{}\" }}",
            self.distance, self.description
        )
    }
}

impl std::error::Error for GeometricError {}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]
    // Assertions compare exactly-representable constants (0.5, 1.0, 2.0)
    // against constructed values — bit equality is the point. (Stable
    // clippy lacks the test-context exemption newer nightly has.)
    use super::*;

    #[test]
    fn test_error_creation() {
        let error = GeometricError::new(0.5, "Test error");
        assert_eq!(error.distance, 0.5);
        assert_eq!(error.description, "Test error");
    }

    #[test]
    fn test_error_from_multivector() {
        let mv = vector(1.0, 2.0, 3.0);
        let error = GeometricError::from_multivector(&mv, "Vector error");

        assert!((error.distance - mv.coefficient_norm()).abs() < 1e-10);
        assert_eq!(error.gradient[0], 1.0);
        assert_eq!(error.gradient[1], 2.0);
        assert_eq!(error.gradient[2], 3.0);
    }

    // The correction is the error multivector in GA3 basis order, `[s, e1,
    // e2, e12, e3, e13, e23, e123]` — the layout `correction_as_ga3` reads
    // it in, and the one every point is given in. `e3` was stored before
    // the bivectors. (Review round 5, R5.7.)
    #[test]
    fn test_correction_is_in_basis_order() {
        use crate::bivector;
        let all = GA3::from_coefficients(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
        let error = GeometricError::from_multivector(&all, "every blade");
        assert_eq!(error.correction, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
        assert_eq!(error.gradient, [1.0, 2.0, 4.0]);
        assert_eq!(error.correction_as_ga3(), all);

        let e3 = GeometricError::from_multivector(&vector(0.0, 0.0, 2.0), "e3");
        assert_eq!(e3.correction, [0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0]);
        let e12 = GeometricError::from_multivector(&bivector(2.0, 0.0, 0.0), "e12");
        assert_eq!(e12.correction, [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn test_within_tolerance() {
        let error = GeometricError::new(0.001, "Small error");
        assert!(error.is_within_tolerance(0.01));
        assert!(!error.is_within_tolerance(0.0001));
    }
}
