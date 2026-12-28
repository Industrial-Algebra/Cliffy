// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! WASM bindings for cliffy-test - Algebraic Testing Framework
//!
//! Exposes the test framework to JavaScript/TypeScript for testing
//! geometric algebra operations in the browser.

use js_sys::Function;
use wasm_bindgen::prelude::*;

// Re-export from cliffy-test
use cliffy_test::error::GeometricError as CoreGeometricError;
use cliffy_test::result::{
    InvariantCategory as CoreInvariantCategory, TestResult as CoreTestResult,
};
use cliffy_test::GA3;

/// Test result from a geometric test
#[wasm_bindgen]
pub struct TestResult {
    inner: CoreTestResult,
}

#[wasm_bindgen]
impl TestResult {
    /// Create a passing test result
    #[wasm_bindgen]
    #[must_use]
    pub fn pass() -> Self {
        Self {
            inner: CoreTestResult::Pass,
        }
    }

    /// Create a failing test result with distance and description
    #[wasm_bindgen(js_name = failWithDistance)]
    #[must_use]
    pub fn fail_with_distance(distance: f64, description: &str) -> Self {
        Self {
            inner: CoreTestResult::fail_with_distance(distance, description),
        }
    }

    /// Create a skipped test result
    #[wasm_bindgen]
    #[must_use]
    pub fn skipped(reason: &str) -> Self {
        Self {
            inner: CoreTestResult::skipped(reason),
        }
    }

    /// Check if test passed
    #[wasm_bindgen(js_name = isPass)]
    #[must_use]
    pub fn is_pass(&self) -> bool {
        self.inner.is_pass()
    }

    /// Check if test failed
    #[wasm_bindgen(js_name = isFail)]
    #[must_use]
    pub fn is_fail(&self) -> bool {
        self.inner.is_fail()
    }

    /// Check if test was skipped
    #[wasm_bindgen(js_name = isSkipped)]
    #[must_use]
    pub fn is_skipped(&self) -> bool {
        matches!(self.inner, CoreTestResult::Skipped(_))
    }

    /// Get the geometric error if test failed
    #[wasm_bindgen]
    #[must_use]
    pub fn error(&self) -> Option<GeometricError> {
        self.inner
            .error()
            .map(|e| GeometricError { inner: e.clone() })
    }

    /// Get the skip reason if test was skipped
    #[wasm_bindgen(js_name = skipReason)]
    #[must_use]
    pub fn skip_reason(&self) -> Option<String> {
        match &self.inner {
            CoreTestResult::Skipped(reason) => Some(reason.clone()),
            _ => None,
        }
    }

    /// Convert to string representation
    #[wasm_bindgen(js_name = toString)]
    #[must_use]
    pub fn to_string_js(&self) -> String {
        match &self.inner {
            CoreTestResult::Pass => "Pass".to_string(),
            CoreTestResult::Fail(e) => {
                format!("Fail: {} (distance: {})", e.description, e.distance)
            }
            CoreTestResult::Skipped(reason) => format!("Skipped: {reason}"),
        }
    }
}

/// Geometric error information for test failures
#[wasm_bindgen]
pub struct GeometricError {
    inner: CoreGeometricError,
}

#[wasm_bindgen]
impl GeometricError {
    /// Create a new geometric error
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(distance: f64, description: &str) -> Self {
        Self {
            inner: CoreGeometricError::new(distance, description),
        }
    }

    /// Get the distance from expected manifold
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn distance(&self) -> f64 {
        self.inner.distance
    }

    /// Get the error description
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn description(&self) -> String {
        self.inner.description.clone()
    }

    /// Get the gradient as [x, y, z]
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn gradient(&self) -> Vec<f64> {
        self.inner.gradient.to_vec()
    }

    /// Get the correction as [s, e1, e2, e12, e3, e13, e23, e123]: the
    /// point's own layout, the order `Manifold.project` takes and returns.
    /// Added to the point, it gives the projection. (`e3` used to come in
    /// the `e12` slot: review round 5, R5.7.)
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn correction(&self) -> Vec<f64> {
        self.inner.correction.to_vec()
    }

    /// Check if error is within tolerance
    #[wasm_bindgen(js_name = isWithinTolerance)]
    #[must_use]
    pub fn is_within_tolerance(&self, epsilon: f64) -> bool {
        self.inner.is_within_tolerance(epsilon)
    }
}

/// Category of invariant
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum InvariantCategory {
    /// Impossible (P = 0) - must never fail
    Impossible = 0,
    /// Rare (0 < P << 1) - bounded failure probability
    Rare = 1,
    /// Emergent (P > 0) - valid but unpredicted
    Emergent = 2,
}

impl From<CoreInvariantCategory> for InvariantCategory {
    fn from(cat: CoreInvariantCategory) -> Self {
        match cat {
            CoreInvariantCategory::Impossible => Self::Impossible,
            CoreInvariantCategory::Rare => Self::Rare,
            CoreInvariantCategory::Emergent => Self::Emergent,
        }
    }
}

/// Result of running an invariant test suite
#[wasm_bindgen]
pub struct InvariantTestReport {
    /// Name of the invariant
    name: String,
    /// Category
    category: InvariantCategory,
    /// Number of samples tested
    samples: usize,
    /// Number of failures
    failures: usize,
    /// Failure rate
    failure_rate: f64,
    /// Whether verified
    verified: bool,
}

#[wasm_bindgen]
impl InvariantTestReport {
    /// Get the invariant name
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// Get the category
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn category(&self) -> InvariantCategory {
        self.category
    }

    /// Get number of samples tested
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn samples(&self) -> usize {
        self.samples
    }

    /// Get number of failures
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn failures(&self) -> usize {
        self.failures
    }

    /// Get the failure rate
    #[wasm_bindgen(getter, js_name = failureRate)]
    #[must_use]
    pub fn failure_rate(&self) -> f64 {
        self.failure_rate
    }

    /// Check if invariant was verified
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn verified(&self) -> bool {
        self.verified
    }
}

/// A geometric manifold for testing state validity
///
/// The JS surface of [`cliffy_test::manifold::Manifold`], which decides everything.
/// It was a second implementation of the same rules, and each of its
/// defects had to be found and fixed twice — in review rounds 3 and 4 of
/// #366 alike.
#[wasm_bindgen]
pub struct Manifold {
    inner: cliffy_test::manifold::Manifold,
}

#[wasm_bindgen]
impl Manifold {
    /// Create a new empty manifold
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            inner: cliffy_test::manifold::Manifold::new(name),
        }
    }

    /// Set the tolerance for membership tests
    #[wasm_bindgen(js_name = withTolerance)]
    #[must_use]
    pub fn with_tolerance(mut self, tolerance: f64) -> Self {
        self.inner = self.inner.with_tolerance(tolerance);
        self
    }

    /// Add a magnitude constraint
    #[wasm_bindgen(js_name = withMagnitude)]
    #[must_use]
    pub fn with_magnitude(mut self, target: f64) -> Self {
        self.inner = self
            .inner
            .with_constraint(cliffy_test::manifold::MagnitudeConstraint::new(target));
        self
    }

    /// Add a unit magnitude constraint
    #[wasm_bindgen(js_name = withUnitMagnitude)]
    #[must_use]
    pub fn with_unit_magnitude(self) -> Self {
        self.with_magnitude(1.0)
    }

    /// Add a scalar constraint
    #[wasm_bindgen(js_name = withScalar)]
    #[must_use]
    pub fn with_scalar(mut self, target: f64) -> Self {
        self.inner = self
            .inner
            .with_constraint(cliffy_test::manifold::ScalarConstraint::new(target));
        self
    }

    /// Add a pure vector constraint (only grade 1 components)
    #[wasm_bindgen(js_name = withPureVector)]
    #[must_use]
    pub fn with_pure_vector(mut self) -> Self {
        self.inner = self
            .inner
            .with_constraint(cliffy_test::manifold::PureVectorConstraint);
        self
    }

    /// Add a pure bivector constraint (only grade 2 components)
    #[wasm_bindgen(js_name = withPureBivector)]
    #[must_use]
    pub fn with_pure_bivector(mut self) -> Self {
        self.inner = self
            .inner
            .with_constraint(cliffy_test::manifold::PureBivectorConstraint);
        self
    }

    /// Check if a point (as [s, e1, e2, e3, e12, e13, e23, e123]) lies on the manifold
    #[wasm_bindgen]
    #[must_use]
    pub fn contains(&self, coeffs: &[f64]) -> bool {
        Self::point(coeffs).is_some_and(|point| self.inner.contains(&point))
    }

    /// Calculate distance from the manifold
    #[wasm_bindgen]
    #[must_use]
    pub fn distance(&self, coeffs: &[f64]) -> f64 {
        Self::point(coeffs).map_or(f64::INFINITY, |point| self.inner.distance(&point))
    }

    /// Project a point onto the manifold
    #[wasm_bindgen]
    #[must_use]
    pub fn project(&self, coeffs: &[f64]) -> Vec<f64> {
        Self::point(coeffs).map_or_else(
            || coeffs.to_vec(),
            |point| {
                let projected = self.inner.project(&point);
                (0..8).map(|i| projected.get(i)).collect()
            },
        )
    }

    /// Verify that a point lies on the manifold
    #[wasm_bindgen]
    #[must_use]
    pub fn verify(&self, coeffs: &[f64]) -> TestResult {
        Self::point(coeffs).map_or_else(
            || {
                TestResult::fail_with_distance(
                    f64::INFINITY,
                    "Invalid coefficients: expected 8 elements",
                )
            },
            |point| TestResult {
                inner: self.inner.verify(&point),
            },
        )
    }

    /// The point behind eight coefficients; `None` for any other count.
    fn point(coeffs: &[f64]) -> Option<GA3> {
        (coeffs.len() == 8).then(|| GA3::from_coefficients(coeffs.to_vec()))
    }
}

/// Zero samples verify nothing: an error, not a report.
fn require_samples(samples: usize) -> Result<(), JsValue> {
    if samples == 0 {
        return Err(JsValue::from_str(
            "sample count must be at least 1: zero samples verify nothing",
        ));
    }
    Ok(())
}

/// Create the unit sphere manifold (pure vectors with magnitude 1)
#[wasm_bindgen(js_name = unitSphere)]
#[must_use]
pub fn unit_sphere() -> Manifold {
    Manifold::new("Unit Sphere")
        .with_pure_vector()
        .with_unit_magnitude()
}

/// Create the rotor manifold (unit magnitude elements)
#[wasm_bindgen(js_name = rotorManifold)]
#[must_use]
pub fn rotor_manifold() -> Manifold {
    Manifold::new("Rotor Manifold").with_unit_magnitude()
}

/// Run an impossible invariant test
///
/// The check function should return a boolean (true = pass, false = fail).
/// This will run the check `samples` times; `verified` is `true` when no
/// sample failed — the rule of `Invariant::verify` in Rust for this
/// category.
/// # Errors
///
/// Returns a `JsValue` when the check callback throws, when `samples` is
/// zero (zero samples verify nothing — review round 5, R5.18: this
/// returned a report with `verified: true` and `failureRate: NaN`), or
/// when any sample of the "impossible" invariant fails.
#[wasm_bindgen(js_name = testImpossible)]
pub fn test_impossible(
    name: &str,
    check: &Function,
    samples: usize,
) -> Result<InvariantTestReport, JsValue> {
    require_samples(samples)?;
    let mut failures = 0;

    for _ in 0..samples {
        let result = check.call0(&JsValue::null())?;

        // Check if result is falsy (failure)
        if !result.is_truthy() {
            failures += 1;
        }
    }

    let failure_rate = failures as f64 / samples as f64;

    Ok(InvariantTestReport {
        name: name.to_string(),
        category: InvariantCategory::Impossible,
        samples,
        failures,
        failure_rate,
        verified: failures == 0,
    })
}

/// Run a rare invariant test with probability bound
///
/// The check function should return a boolean (true = pass, false = fail).
/// This will run the check `samples` times. `verified` is the estimator's
/// verdict on the bound — amari-flynn's Monte Carlo check, exactly what
/// `RareInvariant::verify_probabilistic` reports in Rust
/// (`cliffy_test::invariants::rare_bound_is_verified`) — and not `failureRate <=
/// bound`: by that rule one clean sample verified any bound (review round
/// 5, R5.18). `failureRate` is reported for whoever wants the raw count.
/// # Errors
///
/// Returns a `JsValue` when the check callback throws, or when `samples`
/// is zero (zero samples verify nothing).
#[wasm_bindgen(js_name = testRare)]
pub fn test_rare(
    name: &str,
    probability_bound: f64,
    check: &Function,
    samples: usize,
) -> Result<InvariantTestReport, JsValue> {
    require_samples(samples)?;
    let mut failures = 0;

    for _ in 0..samples {
        let result = check.call0(&JsValue::null())?;

        // Check if result is falsy (failure)
        if !result.is_truthy() {
            failures += 1;
        }
    }

    let failure_rate = failures as f64 / samples as f64;

    Ok(InvariantTestReport {
        name: name.to_string(),
        category: InvariantCategory::Rare,
        samples,
        failures,
        failure_rate,
        verified: cliffy_test::invariants::rare_bound_is_verified(
            samples,
            failures,
            probability_bound,
        ),
    })
}

/// Generate a random GA3 multivector for property testing
#[wasm_bindgen(js_name = randomGA3)]
#[must_use]
pub fn random_ga3() -> Vec<f64> {
    use rand::RngExt;
    let mut rng = rand::rng();
    (0..8).map(|_| rng.random_range(-10.0..10.0)).collect()
}

/// Generate a random unit vector for property testing
#[wasm_bindgen(js_name = randomUnitVector)]
#[must_use]
pub fn random_unit_vector() -> Vec<f64> {
    use rand::RngExt;
    let mut rng = rand::rng();
    let x: f64 = rng.random_range(-1.0..1.0);
    let y: f64 = rng.random_range(-1.0..1.0);
    let z: f64 = rng.random_range(-1.0..1.0);
    let mag = (x * x + y * y + z * z).sqrt();
    if mag > 1e-10 {
        vec![0.0, x / mag, y / mag, 0.0, z / mag, 0.0, 0.0, 0.0]
    } else {
        vec![0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] // fallback to e1
    }
}

/// Generate a random rotor for property testing
#[wasm_bindgen(js_name = randomRotor)]
#[must_use]
pub fn random_rotor() -> Vec<f64> {
    use rand::RngExt;
    let mut rng = rand::rng();

    // Generate random angle
    let angle: f64 = rng.random_range(0.0..std::f64::consts::TAU);
    let half_angle = angle / 2.0;

    // Generate random axis
    let x: f64 = rng.random_range(-1.0..1.0);
    let y: f64 = rng.random_range(-1.0..1.0);
    let z: f64 = rng.random_range(-1.0..1.0);
    let mag = (x * x + y * y + z * z).sqrt();

    if mag < 1e-10 {
        // Identity rotor
        return vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    }

    let nx = x / mag;
    let ny = y / mag;
    let nz = z / mag;

    // Rotor = cos(θ/2) + sin(θ/2)(n_x e23 - n_y e13 + n_z e12)
    let cos_half = half_angle.cos();
    let sin_half = half_angle.sin();

    vec![
        cos_half,       // scalar
        0.0,            // e1
        0.0,            // e2
        sin_half * nz,  // e12
        0.0,            // e3
        -sin_half * ny, // e13
        sin_half * nx,  // e23
        0.0,            // e123
    ]
}

/// Assertion helpers for JavaScript tests
#[wasm_bindgen(js_name = assertGA3Equal)]
#[must_use]
pub fn assert_ga3_equal(a: &[f64], b: &[f64], tolerance: f64) -> TestResult {
    if a.len() != 8 || b.len() != 8 {
        return TestResult::fail_with_distance(
            f64::INFINITY,
            "Invalid GA3: expected 8 coefficients",
        );
    }

    let mut max_diff: f64 = 0.0;
    for i in 0..8 {
        // GA3 always carries 8 coefficients; .get() keeps it panic-free.
        let diff =
            (a.get(i).copied().unwrap_or_default() - b.get(i).copied().unwrap_or_default()).abs();
        if diff > max_diff {
            max_diff = diff;
        }
    }

    if max_diff < tolerance {
        TestResult::pass()
    } else {
        TestResult::fail_with_distance(max_diff, "GA3 values not equal within tolerance")
    }
}

/// Assert magnitude equals expected value
#[wasm_bindgen(js_name = assertMagnitude)]
#[must_use]
pub fn assert_magnitude(coeffs: &[f64], expected: f64, tolerance: f64) -> TestResult {
    if coeffs.len() != 8 {
        return TestResult::fail_with_distance(
            f64::INFINITY,
            "Invalid GA3: expected 8 coefficients",
        );
    }

    let point = GA3::from_coefficients(coeffs.to_vec());
    let actual = point.coefficient_norm();
    let diff = (actual - expected).abs();

    if diff < tolerance {
        TestResult::pass()
    } else {
        TestResult::fail_with_distance(
            diff,
            &format!("Magnitude mismatch: expected {expected}, got {actual}"),
        )
    }
}

/// Assert the value is approximately zero
#[wasm_bindgen(js_name = assertZero)]
#[must_use]
pub fn assert_zero(coeffs: &[f64], tolerance: f64) -> TestResult {
    if coeffs.len() != 8 {
        return TestResult::fail_with_distance(
            f64::INFINITY,
            "Invalid GA3: expected 8 coefficients",
        );
    }

    let point = GA3::from_coefficients(coeffs.to_vec());
    let mag = point.coefficient_norm();

    if mag < tolerance {
        TestResult::pass()
    } else {
        TestResult::fail_with_distance(mag, "Value should be zero")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A projection lands ON the manifold, at any scale. The copy this
    // was divided by `coefficient_norm`, which overflows for `(MAX, MAX,
    // 0)` — the projection was the zero vector, off the sphere — and
    // underflows to `0` for a `1e-200` point, which came back unprojected.
    // (Round 2, R2.8.) Through the public surface, as JS sees it.
    #[test]
    fn magnitude_projection_lands_on_the_manifold_at_any_scale() {
        let at = |target: f64| Manifold::new("m").with_magnitude(target);
        let coeffs = |g: &GA3| -> Vec<f64> { (0..8).map(|i| g.get(i)).collect() };

        let huge = vec![0.0, f64::MAX, f64::MAX, 0.0, 0.0, 0.0, 0.0, 0.0];
        let projected = GA3::from_coefficients(at(5.0).project(&huge));
        assert!((projected.coefficient_norm() - 5.0).abs() < 1e-9);

        let tiny = vec![0.0, 1e-200, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let projected = GA3::from_coefficients(at(1.0).project(&tiny));
        assert!((projected.coefficient_norm() - 1.0).abs() < 1e-9);

        assert_eq!(
            at(5.0).project(&coeffs(&GA3::zero())),
            coeffs(&GA3::zero()),
            "nothing to project"
        );

        let sphere = unit_sphere();
        let point = GA3::from_coefficients(vec![0.0, f64::MAX, f64::MAX, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(sphere.contains(&sphere.project(&coeffs(&point))));
        assert!(sphere.contains(&sphere.project(&[0.0, 1e-200, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])));
    }

    // Round 4, R4.6–R4.7: a `NaN` in a slot no constraint reads measured
    // distance `0`, was contained and verified `Pass` — on a pure-vector
    // manifold, and on one with no constraint; and the scale factor
    // `target / norm` overflowed to `inf` for `0.5` at target `1e308`
    // (`[NaN, inf, NaN, …]`, where `[0, 1e308, 0, …]` is representable)
    // and was subnormal for `MAX` at target `1e-8` (`9.999999939225289e-9`).
    #[test]
    fn a_non_finite_coefficient_fails_every_manifold_and_a_magnitude_projection_is_exact() {
        let nan = [0.0, f64::NAN, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for manifold in [
            Manifold::new("none"),
            Manifold::new("vector").with_pure_vector(),
            Manifold::new("scalar").with_scalar(0.0),
        ] {
            assert!(manifold.distance(&nan).is_nan(), "{}", manifold.inner.name);
            assert!(!manifold.contains(&nan), "{}", manifold.inner.name);
            let result = manifold.verify(&nan);
            assert!(result.is_fail(), "{}", manifold.inner.name);
            assert_eq!(result.error().unwrap().distance(), f64::INFINITY);
        }

        let large = Manifold::new("large").with_magnitude(1e308);
        assert_eq!(
            large.project(&[0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            vec![0.0, 1e308, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert!(large.contains(&[0.0, 1e308, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let small = Manifold::new("small").with_magnitude(1e-8);
        assert_eq!(
            small.project(&[0.0, f64::MAX, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            vec![0.0, 1e-8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
    }

    // Round 3, R3.1–R3.2: the fallback multiplied by `1.0 / largest`, which
    // is `inf` for a subnormal `largest`, and the `f64::max` reduction
    // dropped NaN — a NaN point measured distance `0` and verified `Pass`.
    #[test]
    fn subnormal_projection_is_finite_and_non_finite_points_fail() {
        let sphere = unit_sphere();
        for magnitude in [f64::from_bits(1), 1e-309] {
            let projected = sphere.project(&[0.0, magnitude, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
            assert_eq!(
                projected,
                vec![0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                "{magnitude:e}"
            );
            assert!(sphere.contains(&projected), "{magnitude:e}");
            assert!(sphere.verify(&projected).is_pass(), "{magnitude:e}");
        }

        let nan = [0.0, f64::NAN, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(!sphere.contains(&nan));
        assert!(sphere.distance(&nan).is_nan());
        let result = sphere.verify(&nan);
        assert!(result.is_fail());
        let error = result.error().expect("a failure carries its error");
        assert_eq!(error.distance(), f64::INFINITY);

        let inf = [0.0, f64::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(!sphere.contains(&inf));
        assert!(sphere.verify(&inf).is_fail());
    }
}
