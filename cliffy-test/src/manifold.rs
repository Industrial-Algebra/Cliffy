// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Manifold testing - verify states lie on expected geometric manifolds
//!
//! Valid states form geometric manifolds. Testing verifies that state
//! transformations keep states on the manifold.

use crate::error::GeometricError;
use crate::result::TestResult;
use crate::{bivector, vector, GA3};

/// A constraint on a geometric manifold
pub trait ManifoldConstraint: Send + Sync {
    /// Check if a point satisfies this constraint
    fn satisfied(&self, point: &GA3) -> bool;

    /// Calculate distance from this constraint
    fn distance(&self, point: &GA3) -> f64;

    /// Project a point onto the constraint surface
    fn project(&self, point: &GA3) -> GA3;

    /// Description of this constraint
    fn description(&self) -> &str;
}

/// A geometric manifold defined by constraints
pub struct Manifold {
    /// Name of the manifold
    pub name: String,
    /// Constraints defining the manifold
    constraints: Vec<Box<dyn ManifoldConstraint>>,
    /// Tolerance for membership tests
    pub tolerance: f64,
}

impl Manifold {
    /// Create a new empty manifold
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            constraints: Vec::new(),
            tolerance: 1e-10,
        }
    }

    /// Set the tolerance for membership tests
    #[must_use]
    pub const fn with_tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self
    }

    /// Add a constraint to the manifold
    #[must_use]
    pub fn with_constraint(mut self, constraint: impl ManifoldConstraint + 'static) -> Self {
        self.constraints.push(Box::new(constraint));
        self
    }

    /// Check if a point lies on the manifold: its distance is below the
    /// tolerance. A point with a non-finite coefficient never lies on a
    /// manifold, whatever its constraints read.
    #[must_use]
    pub fn contains(&self, point: &GA3) -> bool {
        self.distance(point) < self.tolerance
    }

    /// Calculate distance from the manifold: the largest constraint distance
    ///
    /// `NaN` when the point has a coefficient that is not finite — on no
    /// manifold, whatever its constraints read, so this is decided before
    /// any constraint is consulted. `inf` when a constraint distance
    /// overflows.
    #[must_use]
    pub fn distance(&self, point: &GA3) -> f64 {
        if !is_finite(point) {
            return f64::NAN;
        }
        self.constraints
            .iter()
            .map(|c| c.distance(point))
            .fold(0.0, furthest)
    }

    /// Project a point onto the manifold
    ///
    /// Iteratively projects through all constraints.
    /// Note: This is an approximation for non-convex manifolds.
    #[must_use]
    pub fn project(&self, point: &GA3) -> GA3 {
        let mut result = point.clone();
        for _ in 0..10 {
            // Max iterations
            let mut changed = false;
            for constraint in &self.constraints {
                if constraint.distance(&result) >= self.tolerance {
                    result = constraint.project(&result);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        result
    }

    /// Verify that a point lies on the manifold
    #[must_use]
    #[allow(clippy::arithmetic_side_effects)] // GA domain arithmetic: custom Multivector operators, pure and panic-free
    pub fn verify(&self, point: &GA3) -> TestResult {
        let dist = self.distance(point);
        if dist.is_nan() {
            // A point with a non-finite coefficient is on no manifold, and
            // has no distance to report: say so, with `INFINITY` as the
            // distance.
            let mut error = GeometricError::from_multivector(
                point,
                format!(
                    "Point has a non-finite coefficient, so it is not on manifold '{}'",
                    self.name
                ),
            );
            error.distance = f64::INFINITY;
            return TestResult::Fail(error);
        }
        if dist < self.tolerance {
            TestResult::Pass
        } else {
            let projected = self.project(point);
            let error_mv = &projected - point;
            let mut error = GeometricError::from_multivector(
                &error_mv,
                format!("Point not on manifold '{}'", self.name),
            );
            error.distance = dist;
            TestResult::Fail(error)
        }
    }
}

/// Whether every coefficient of the point is finite.
fn is_finite(point: &GA3) -> bool {
    (0..8).all(|i| point.get(i).is_finite())
}

/// Euclidean norm of finite coefficients, computed without under- or
/// overflow: by the largest, then the others relative to it. `inf` only
/// when the true norm overflows. The squares of the forbidden grades of a
/// `1e-200` point underflowed to `0` — distance `0`, on the manifold —
/// and those of a `1e200` point overflowed to `inf` (review round 5,
/// R5.8).
fn norm_of(parts: &[f64]) -> f64 {
    let largest = parts
        .iter()
        .fold(0.0_f64, |farthest, c| farthest.max(c.abs()));
    if largest == 0.0 {
        return 0.0;
    }
    let squares: f64 = parts.iter().map(|c| (c / largest) * (c / largest)).sum();
    largest * squares.sqrt()
}

/// The larger of two constraint distances; `NaN` when either is `NaN`
///
/// `f64::max` ignores a `NaN` operand, which measured a point with a
/// `NaN` coefficient at distance `0` — on every manifold.
fn furthest(acc: f64, distance: f64) -> f64 {
    match acc.partial_cmp(&distance) {
        Some(std::cmp::Ordering::Less) => distance,
        Some(_) => acc,
        None => f64::NAN,
    }
}

/// Constraint: magnitude equals a specific value
pub struct MagnitudeConstraint {
    target: f64,
}

impl MagnitudeConstraint {
    /// Create a magnitude constraint
    #[must_use]
    pub const fn new(target: f64) -> Self {
        Self { target }
    }

    /// Create a unit magnitude constraint (magnitude = 1)
    #[must_use]
    pub const fn unit() -> Self {
        Self { target: 1.0 }
    }
}

impl ManifoldConstraint for MagnitudeConstraint {
    fn satisfied(&self, point: &GA3) -> bool {
        (point.coefficient_norm() - self.target).abs() < 1e-10
    }

    fn distance(&self, point: &GA3) -> f64 {
        (point.coefficient_norm() - self.target).abs()
    }

    #[allow(clippy::arithmetic_side_effects)] // GA domain arithmetic: custom Multivector operators, pure and panic-free
    fn project(&self, point: &GA3) -> GA3 {
        // The ordinary path: one scale factor, `target / norm`. It is
        // usable only when it is a normal, finite number — `1e308 / 0.5`
        // overflows to `inf` and turns the projection into `inf` and
        // `NaN`, and `1e-8 / MAX` is subnormal, with no digits left to
        // scale by (the projection came out `9.999999939225289e-9`).
        let mag = point.coefficient_norm();
        let factor = self.target / mag;
        if mag.is_finite() && factor.is_normal() {
            // A normal factor can still overflow the product: `MAX / 3`
            // rounds up enough that `3 · (MAX / 3)` is `inf` (review round
            // 5, R5.6). The candidate is checked, not the factor alone.
            let candidate = point * factor;
            if is_finite(&candidate) {
                return candidate;
            }
        }
        // Otherwise normalise the direction with bounded arithmetic, then
        // apply the target. The norm is `0` or `inf` — under- or overflow
        // of the naive square, for a point at a tiny or huge scale — or the
        // point is zero, or the factor does not fit. Divide each
        // coefficient by the largest (never multiply by the reciprocal,
        // which overflows to `inf` once the largest is small enough): the
        // scaled point has coefficients in `[-1, 1]` and a norm in
        // `[1, 2√2]`, so the unit direction has coefficients of at most
        // `1`, and `unit * target` cannot overflow for a finite target.
        // Nothing to project when the largest coefficient is zero or not
        // finite.
        let largest = (0..8).map(|i| point.get(i).abs()).fold(0.0, furthest);
        if !largest.is_finite() || largest == 0.0 {
            return point.clone();
        }
        let scaled = GA3::from_coefficients((0..8).map(|i| point.get(i) / largest).collect());
        let scaled_norm = scaled.coefficient_norm();
        let unit = scaled * (1.0 / scaled_norm);
        unit * self.target
    }

    fn description(&self) -> &'static str {
        "Magnitude constraint"
    }
}

/// Constraint: scalar part equals a specific value
pub struct ScalarConstraint {
    target: f64,
}

impl ScalarConstraint {
    /// Create a scalar constraint
    #[must_use]
    pub const fn new(target: f64) -> Self {
        Self { target }
    }

    /// Create a zero scalar constraint
    #[must_use]
    pub const fn zero() -> Self {
        Self { target: 0.0 }
    }
}

impl ManifoldConstraint for ScalarConstraint {
    fn satisfied(&self, point: &GA3) -> bool {
        (point.get(0) - self.target).abs() < 1e-10
    }

    fn distance(&self, point: &GA3) -> f64 {
        (point.get(0) - self.target).abs()
    }

    fn project(&self, point: &GA3) -> GA3 {
        // Create new multivector with modified scalar
        let mut coeffs: Vec<f64> = (0..8).map(|i| point.get(i)).collect();
        // Set scalar to target (coefficient 0 always exists here)
        if let Some(scalar) = coeffs.get_mut(0) {
            *scalar = self.target;
        }
        GA3::from_coefficients(coeffs)
    }

    fn description(&self) -> &'static str {
        "Scalar constraint"
    }
}

/// Constraint: point is a pure vector (only grade 1 components)
///
/// In GA3 basis indices:
/// - 0 = scalar, 1 = e1, 2 = e2, 3 = e12, 4 = e3, 5 = e13, 6 = e23, 7 = e123
/// - Vector components are at indices 1, 2, 4 (e1, e2, e3)
pub struct PureVectorConstraint;

impl ManifoldConstraint for PureVectorConstraint {
    fn satisfied(&self, point: &GA3) -> bool {
        let s = point.get(0).abs(); // scalar
        let b12 = point.get(3).abs(); // e12
        let b13 = point.get(5).abs(); // e13
        let b23 = point.get(6).abs(); // e23
        let tri = point.get(7).abs(); // e123
        s < 1e-10 && b12 < 1e-10 && b13 < 1e-10 && b23 < 1e-10 && tri < 1e-10
    }

    fn distance(&self, point: &GA3) -> f64 {
        norm_of(&[
            point.get(0),
            point.get(3),
            point.get(5),
            point.get(6),
            point.get(7),
        ])
    }

    fn project(&self, point: &GA3) -> GA3 {
        // Extract only vector components (e1, e2, e3 at indices 1, 2, 4)
        vector(point.get(1), point.get(2), point.get(4))
    }

    fn description(&self) -> &'static str {
        "Pure vector constraint"
    }
}

/// Constraint: point is a pure bivector (only grade 2 components)
///
/// In GA3 basis indices:
/// - Bivector components are at indices 3, 5, 6 (e12, e13, e23)
pub struct PureBivectorConstraint;

impl ManifoldConstraint for PureBivectorConstraint {
    fn satisfied(&self, point: &GA3) -> bool {
        let s = point.get(0).abs(); // scalar
        let v1 = point.get(1).abs(); // e1
        let v2 = point.get(2).abs(); // e2
        let v3 = point.get(4).abs(); // e3
        let tri = point.get(7).abs(); // e123
        s < 1e-10 && v1 < 1e-10 && v2 < 1e-10 && v3 < 1e-10 && tri < 1e-10
    }

    fn distance(&self, point: &GA3) -> f64 {
        norm_of(&[
            point.get(0),
            point.get(1),
            point.get(2),
            point.get(4),
            point.get(7),
        ])
    }

    fn project(&self, point: &GA3) -> GA3 {
        // Extract only bivector components (e12, e13, e23 at indices 3, 5, 6)
        bivector(point.get(3), point.get(5), point.get(6))
    }

    fn description(&self) -> &'static str {
        "Pure bivector constraint"
    }
}

/// Create the unit sphere manifold (vectors with magnitude 1)
#[must_use]
pub fn unit_sphere() -> Manifold {
    Manifold::new("Unit Sphere")
        .with_constraint(PureVectorConstraint)
        .with_constraint(MagnitudeConstraint::unit())
}

/// Create the rotor manifold (even-grade elements with unit magnitude)
#[must_use]
pub fn rotor_manifold() -> Manifold {
    Manifold::new("Rotor Manifold").with_constraint(MagnitudeConstraint::unit())
    // Note: Rotors are even-grade (scalar + bivector), but verifying
    // the even-grade constraint is more complex in practice
}

#[cfg(test)]
mod tests {
    use super::*;

    // A projection lands ON the manifold, at any scale. Dividing by
    // `coefficient_norm` overflowed for `(MAX, MAX, 0)` — the projection
    // was the zero vector, off the sphere — and a `1e-200` point, whose
    // norm underflows, came back unprojected. (Round 2, R2.8.)
    fn coefficients(point: &GA3) -> [f64; 8] {
        let mut out = [0.0; 8];
        for (slot, value) in out.iter_mut().enumerate() {
            *value = point.get(slot);
        }
        out
    }

    #[test]
    fn projection_lands_on_the_manifold_at_any_scale() {
        let sphere = MagnitudeConstraint::new(5.0);
        let huge = vector(f64::MAX, f64::MAX, 0.0);
        let projected = sphere.project(&huge);
        assert!(sphere.satisfied(&projected), "coefficients {projected:?}");
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert!((projected.get(1) / 5.0 - half).abs() < 1e-12);
        assert!((projected.get(2) / 5.0 - half).abs() < 1e-12);

        let tiny = vector(1e-200, 0.0, 0.0);
        let projected = MagnitudeConstraint::unit().project(&tiny);
        assert!(MagnitudeConstraint::unit().satisfied(&projected));

        // Through the public surface (review round 2, R2.8): the unit sphere
        // contains its own projection of a multi-`MAX` point and of a tiny one.
        let sphere = unit_sphere();
        assert!(sphere.contains(&sphere.project(&huge)));
        assert!(sphere.contains(&sphere.project(&tiny)));

        // Nothing to project.
        let zero = vector(0.0, 0.0, 0.0);
        let coeffs = |m: &GA3| (0..8).map(|i| m.get(i).to_bits()).collect::<Vec<_>>();
        assert_eq!(coeffs(&sphere.project(&zero)), coeffs(&zero));
    }

    // Subnormal scales and non-finite points (review round 3, R3.1–R3.2).
    // The rescaling fallback multiplied by `1.0 / largest`, which is `inf`
    // once `largest` is subnormal (below about `5.6e-309`): the minimum
    // subnormal and `1e-309` both projected to three NaNs. And the distance
    // reduction folded with `f64::max`, which ignores a NaN operand, so a
    // point with a NaN coefficient measured distance `0` and verified
    // `Pass`.
    #[test]
    fn subnormal_points_project_and_non_finite_points_are_off_the_manifold() {
        let sphere = unit_sphere();
        for magnitude in [f64::from_bits(1), 1e-309] {
            let projected = sphere.project(&vector(magnitude, 0.0, 0.0));
            let coeffs: Vec<f64> = (0..8).map(|i| projected.get(i)).collect();
            assert_eq!(
                coeffs,
                vec![0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                "{magnitude:e}"
            );
            assert!(sphere.contains(&projected), "{magnitude:e}");
            assert!(matches!(sphere.verify(&projected), TestResult::Pass));
        }

        for coefficient in [f64::NAN, f64::INFINITY] {
            let point = vector(coefficient, 0.0, 0.0);
            assert!(!sphere.contains(&point), "{coefficient}");
            assert!(
                matches!(sphere.verify(&point), TestResult::Fail(_)),
                "{coefficient}"
            );
        }

        // A NaN point has no distance to report: the reduction must not
        // drop the NaN and answer `0`, and the failure reports `INFINITY`.
        let nan = vector(f64::NAN, 0.0, 0.0);
        assert!(sphere.distance(&nan).is_nan());
        match sphere.verify(&nan) {
            TestResult::Fail(error) => assert_eq!(error.distance, f64::INFINITY),
            other => panic!("a NaN point verified as {other:?}"),
        }
    }

    // A point with a non-finite coefficient is on no manifold — whatever
    // its constraints read. The distance reduction kept a `NaN` only when
    // a constraint read that coefficient; `PureVectorConstraint` reads
    // grades 0, 2 and 3, so a `NaN` at `e1` measured `0`: distance `0`,
    // contained, verified. So did a manifold with no constraint at all,
    // and the same in built JS. (Round 4, R4.6.)
    #[test]
    fn a_non_finite_coefficient_is_off_every_manifold_whatever_its_constraints_read() {
        let manifolds = [
            Manifold::new("none"),
            Manifold::new("vector").with_constraint(PureVectorConstraint),
            Manifold::new("scalar").with_constraint(ScalarConstraint::zero()),
            Manifold::new("bivector").with_constraint(PureBivectorConstraint),
            unit_sphere(),
        ];
        for coefficient in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for slot in 0..8 {
                let mut coefficients = [0.0; 8];
                coefficients[slot] = coefficient;
                let point = GA3::from_coefficients(coefficients.to_vec());
                for manifold in &manifolds {
                    assert!(
                        manifold.distance(&point).is_nan(),
                        "{coefficient} at {slot} on '{}'",
                        manifold.name
                    );
                    assert!(
                        !manifold.contains(&point),
                        "{coefficient} at {slot} on '{}'",
                        manifold.name
                    );
                    match manifold.verify(&point) {
                        TestResult::Fail(error) => {
                            assert_eq!(error.distance, f64::INFINITY, "{coefficient} at {slot}");
                            assert!(
                                error.description.contains("non-finite"),
                                "{coefficient} at {slot}: {}",
                                error.description
                            );
                        }
                        other => panic!(
                            "{coefficient} at {slot} on '{}' verified as {other:?}",
                            manifold.name
                        ),
                    }
                }
            }
        }
    }

    // A magnitude projection lands exactly where it can: the direction is
    // normalised with bounded arithmetic before the target is applied.
    // The scale factor `target / norm` overflowed to `inf` for `0.5 e1`
    // at target `1e308` — a result that is exactly representable — and
    // came back `[NaN, inf, NaN, …]`; and it was subnormal for `MAX e1`
    // at target `1e-8`, so the projection was `9.999999939225289e-9`, seven
    // parts in a billion off. (Round 4, R4.7; on `develop` too.)
    #[test]
    fn a_magnitude_projection_is_exact_where_the_answer_is_representable() {
        let at = |target: f64| Manifold::new("m").with_constraint(MagnitudeConstraint::new(target));
        let large = at(1e308);
        let projected = large.project(&vector(0.5, 0.0, 0.0));
        assert_eq!(
            coefficients(&projected),
            [0.0, 1e308, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert!(large.contains(&projected));

        let small = at(1e-8);
        let projected = small.project(&vector(f64::MAX, 0.0, 0.0));
        assert_eq!(
            coefficients(&projected),
            [0.0, 1e-8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert!(small.contains(&projected));

        // The ordinary path is unchanged: `x * (target / |x|)`.
        let ordinary = at(5.0);
        let x = vector(1.0, 2.0, 3.0);
        let expected = x.clone() * (5.0 / x.coefficient_norm());
        assert_eq!(coefficients(&ordinary.project(&x)), coefficients(&expected));
    }

    #[test]
    fn test_magnitude_constraint() {
        let constraint = MagnitudeConstraint::unit();
        let unit_vec = vector(1.0, 0.0, 0.0);
        assert!(constraint.satisfied(&unit_vec));

        let non_unit = vector(2.0, 0.0, 0.0);
        assert!(!constraint.satisfied(&non_unit));

        let projected = constraint.project(&non_unit);
        assert!(constraint.satisfied(&projected));
    }

    #[test]
    fn test_manifold_contains() {
        let manifold = unit_sphere();

        let on_sphere = vector(1.0, 0.0, 0.0);
        assert!(manifold.contains(&on_sphere));

        let off_sphere = vector(2.0, 0.0, 0.0);
        assert!(!manifold.contains(&off_sphere));
    }

    #[test]
    fn test_manifold_project() {
        let manifold = unit_sphere();

        let off_sphere = vector(3.0, 4.0, 0.0);
        let projected = manifold.project(&off_sphere);

        assert!(
            manifold.contains(&projected),
            "Projected point should be on sphere"
        );
        assert!(
            (projected.coefficient_norm() - 1.0).abs() < 1e-10,
            "Projected magnitude should be 1"
        );
    }

    #[test]
    fn test_manifold_verify() {
        let manifold = unit_sphere();

        let on = vector(0.0, 1.0, 0.0);
        assert!(manifold.verify(&on).is_pass());

        let off = vector(0.0, 2.0, 0.0);
        let result = manifold.verify(&off);
        assert!(result.is_fail());

        if let TestResult::Fail(error) = result {
            assert!(error.distance > 0.0);
        }
    }

    // A normal scale factor is not enough: the product can still overflow.
    // `MAX / 3` is normal, and rounds up enough that `3 · (MAX / 3)` is
    // `inf`; the projection of `3 e1` onto magnitude `MAX` was `inf e1`,
    // off the manifold, where the answer `MAX e1` is exactly
    // representable. (Review round 5, R5.6: round 4 checked the factor,
    // not the product.) Finite targets from `MAX` down, with factors both
    // sides of `1`, land on the manifold.
    #[test]
    fn a_normal_factor_cannot_overflow_the_projection() {
        let constraint = MagnitudeConstraint::new(f64::MAX);
        let projected = constraint.project(&vector(0.0, 3.0, 0.0));
        assert_eq!(coefficients(&projected)[2], f64::MAX);
        assert!(is_finite(&projected), "{projected:?}");

        let points = [
            vector(3.0, 0.0, 0.0),
            vector(1.0, 2.0, 3.0),
            vector(0.5, 0.0, 0.0),
            vector(7.0, 0.0, 0.0),
            vector(1e-300, 2e-300, 0.0),
            vector(1e300, 0.0, 0.0),
        ];
        for target in [f64::MAX, 5e307, 1e308, 1.0, 1e-10, 1e-300] {
            let constraint = MagnitudeConstraint::new(target);
            for point in &points {
                let projected = constraint.project(point);
                assert!(is_finite(&projected), "target {target:e}: {projected:?}");
                // On the manifold, relative to the target and in arithmetic
                // that cannot overflow: a multi-coefficient point at
                // magnitude `MAX` has a true norm a hair above `MAX` (the
                // factor is rounded up half an ulp), which is as close as
                // binary64 gets — and its naive norm is `inf`.
                assert!(is_finite(&projected), "target {target:e}: {projected:?}");
                let over_target: f64 = coefficients(&projected)
                    .iter()
                    .map(|c| (c / target) * (c / target))
                    .sum();
                assert!(
                    (over_target.sqrt() - 1.0).abs() <= 8.0 * f64::EPSILON,
                    "target {target:e}, {point:?}: {} over the target",
                    over_target.sqrt()
                );
                // The direction is kept: each coefficient over the largest,
                // before and after. (Not the scale factor: for `MAX` it is
                // exactly the product that overflows.)
                let (before, after) = (coefficients(point), coefficients(&projected));
                let largest = |c: &[f64; 8]| c.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
                let (top_before, top_after) = (largest(&before), largest(&after));
                for slot in 0..8 {
                    if before[slot].abs() >= top_before * 1e-3 {
                        let (was, is) = (before[slot] / top_before, after[slot] / top_after);
                        assert!(
                            (is - was).abs() <= 8.0 * f64::EPSILON,
                            "target {target:e}, slot {slot}: {was:e} -> {is:e}"
                        );
                    }
                }
            }
        }
    }

    // The correction is in the layout of the point it corrects: the eight
    // coefficients in GA3 basis order, `[s, e1, e2, e12, e3, e13, e23,
    // e123]`, the order `project` takes and returns. It was stored with
    // `e3` before the bivectors — `[s, e1, e2, e3, e12, …]` — and read
    // back as basis order, so `2 e3`'s correction of `-e3` came out in the
    // `e12` slot. Round 4 made the wasm `verify` return this error, and
    // so shipped the wrong blade to JavaScript. (Review round 5, R5.7.)
    #[test]
    fn the_correction_is_in_the_layout_of_the_point() {
        let zero = GA3::zero();
        for (manifold, point, correction) in [
            (unit_sphere(), vector(0.0, 0.0, 2.0), vector(0.0, 0.0, -1.0)),
            (
                Manifold::new("v").with_constraint(PureVectorConstraint),
                GA3::scalar(2.0),
                GA3::scalar(-2.0),
            ),
            (
                Manifold::new("v").with_constraint(PureVectorConstraint),
                bivector(2.0, 0.0, 0.0),
                bivector(-2.0, 0.0, 0.0),
            ),
            (
                Manifold::new("b").with_constraint(PureBivectorConstraint),
                vector(2.0, 0.0, 0.0),
                vector(-2.0, 0.0, 0.0),
            ),
        ] {
            let TestResult::Fail(error) = manifold.verify(&point) else {
                panic!("off the manifold verified as pass");
            };
            assert_eq!(error.correction, coefficients(&correction), "{point:?}");
            assert_eq!(error.correction_as_ga3(), correction);
            // What the doc of the field promises.
            let corrected = &point + &error.correction_as_ga3();
            assert_eq!(corrected, manifold.project(&point));
            assert!(manifold.contains(&corrected));
        }
        assert_eq!(zero, GA3::zero());
    }

    // A forbidden grade is measured, however small or large: the excluded
    // coefficients' norm underflowed for `1e-200` — distance `0`, on the
    // manifold, `Pass`, an unchanged "projection" — and overflowed to
    // `inf` for `1e200`. The projection's stopping rule goes by the
    // distance, so a tolerance the distance could not reach stopped it at
    // once. (Review round 5, R5.8.) The norm is that of what the
    // projection removes, by the range-safe `coefficient_norm`.
    #[test]
    fn a_forbidden_grade_is_measured_however_small_or_large() {
        let tiny = GA3::scalar(1e-200);
        let zero_scalar = GA3::zero();
        for name in ["v", "b"] {
            let mut manifold = Manifold::new(name).with_tolerance(1e-210);
            if name == "v" {
                manifold = manifold.with_constraint(PureVectorConstraint);
            } else {
                manifold = manifold.with_constraint(PureBivectorConstraint);
            }
            assert_eq!(manifold.distance(&tiny), 1e-200, "{name}");
            assert!(!manifold.contains(&tiny), "{name}");
            assert!(manifold.verify(&tiny).is_fail(), "{name}");
            assert_eq!(manifold.project(&tiny), zero_scalar, "{name}");
        }
        let bivector_only = Manifold::new("b").with_constraint(PureBivectorConstraint);
        let large = vector(1e200, 1e200, 0.0);
        let distance = bivector_only.distance(&large);
        assert!(
            (distance - 1e200 * std::f64::consts::SQRT_2).abs() <= 1e200,
            "{distance:e}"
        );
        assert_eq!(bivector_only.project(&large), GA3::zero());
    }
}
