// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Generators for property-based testing with `QuickCheck`
//!
//! These generators create random geometric algebra elements for testing:
//! - Arbitrary GA3 multivectors
//! - Unit vectors
//! - Rotors (unit versors)
//! - Bivectors

use crate::{bivector, vector, GA3};
use quickcheck::{Arbitrary, Gen};

/// Generate a random f64 in a range using `QuickCheck`'s Gen
fn gen_f64_range(g: &mut Gen, min: f64, max: f64) -> f64 {
    // Use u64::arbitrary and normalize to the desired range
    // This avoids NaN/infinity issues from f64::arbitrary
    let val: u64 = u64::arbitrary(g);
    // Normalize to [0, 1)
    let normalized = (val as f64) / (u64::MAX as f64);
    normalized.mul_add(max - min, min)
}

/// Scale to unit COEFFICIENT norm; zero for the exact zero element.
///
/// amari-core 0.25 removed the indefinite-metric `Multivector::normalize`
/// (CORE-07: a null blade would divide by ~0 and the 1e-14 prune made the
/// result scale-dependent). For the GA3 generators here — vectors and
/// bivectors in Cl(3,0,0), where coefficient norm and metric magnitude
/// coincide — this explicit form is the faithful replacement and never
/// prunes: the callers' own magnitude guards decide what is "too small".
fn unit_coefficient(mv: &GA3) -> GA3 {
    let norm = mv.coefficient_norm();
    if norm > 0.0 {
        mv * (1.0 / norm)
    } else {
        GA3::zero()
    }
}

/// Generate an arbitrary GA3 multivector
pub fn arbitrary_ga3(g: &mut Gen) -> GA3 {
    let coeffs: Vec<f64> = vec![
        gen_f64_range(g, -10.0, 10.0), // scalar
        gen_f64_range(g, -10.0, 10.0), // e1
        gen_f64_range(g, -10.0, 10.0), // e2
        gen_f64_range(g, -10.0, 10.0), // e12
        gen_f64_range(g, -10.0, 10.0), // e3
        gen_f64_range(g, -10.0, 10.0), // e13
        gen_f64_range(g, -10.0, 10.0), // e23
        gen_f64_range(g, -10.0, 10.0), // e123
    ];
    GA3::from_coefficients(coeffs)
}

/// Generate an arbitrary vector (grade 1 element)
pub fn arbitrary_vector(g: &mut Gen) -> GA3 {
    vector(
        gen_f64_range(g, -10.0, 10.0),
        gen_f64_range(g, -10.0, 10.0),
        gen_f64_range(g, -10.0, 10.0),
    )
}

/// Generate an arbitrary unit vector
pub fn arbitrary_unit_vector(g: &mut Gen) -> GA3 {
    loop {
        let v = vector(
            gen_f64_range(g, -1.0, 1.0),
            gen_f64_range(g, -1.0, 1.0),
            gen_f64_range(g, -1.0, 1.0),
        );
        let mag = v.coefficient_norm();
        if mag > 0.1 {
            // Avoid division by very small numbers
            return unit_coefficient(&v);
        }
    }
}

/// Generate an arbitrary rotor (unit versor)
///
/// A rotor is constructed as exp(B/2) where B is a bivector representing
/// the rotation plane and angle.
#[allow(clippy::arithmetic_side_effects)] // GA domain arithmetic: custom Multivector operators, pure and panic-free
pub fn arbitrary_rotor(g: &mut Gen) -> GA3 {
    // Generate random bivector for rotation plane
    let angle: f64 = gen_f64_range(g, 0.0, std::f64::consts::TAU);
    let half_angle = angle / 2.0;

    // Generate a random unit bivector
    let bx: f64 = gen_f64_range(g, -1.0, 1.0);
    let by: f64 = gen_f64_range(g, -1.0, 1.0);
    let bz: f64 = gen_f64_range(g, -1.0, 1.0);
    let b = bivector(bx, by, bz);
    let b_mag = b.coefficient_norm();

    if b_mag > 0.1 {
        let b_unit = unit_coefficient(&b);

        // Rotor = cos(θ/2) + sin(θ/2) * B
        let scalar_part = GA3::scalar(half_angle.cos());
        let bivector_part = &b_unit * half_angle.sin();
        &scalar_part + &bivector_part
    } else {
        // Degenerate case - return identity rotor
        GA3::scalar(1.0)
    }
}

/// Generate an arbitrary bivector (grade 2 element)
pub fn arbitrary_bivector(g: &mut Gen) -> GA3 {
    bivector(
        gen_f64_range(g, -10.0, 10.0), // e12
        gen_f64_range(g, -10.0, 10.0), // e13
        gen_f64_range(g, -10.0, 10.0), // e23
    )
}

/// Wrapper for `QuickCheck` Arbitrary trait
#[derive(Clone, Debug)]
pub struct ArbitraryGA3(pub GA3);

impl Arbitrary for ArbitraryGA3 {
    fn arbitrary(g: &mut Gen) -> Self {
        Self(arbitrary_ga3(g))
    }

    #[allow(clippy::arithmetic_side_effects)] // GA domain arithmetic: custom Multivector operators, pure and panic-free
    fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
        // Shrink by reducing magnitude
        let mv = self.0.clone();
        let mag = mv.coefficient_norm();
        if mag < 0.01 {
            Box::new(std::iter::empty())
        } else {
            let shrunk = &mv * 0.5;
            Box::new(std::iter::once(Self(shrunk)))
        }
    }
}

/// Wrapper for arbitrary vectors
#[derive(Clone, Debug)]
pub struct ArbitraryVector(pub GA3);

impl Arbitrary for ArbitraryVector {
    fn arbitrary(g: &mut Gen) -> Self {
        Self(arbitrary_vector(g))
    }
}

/// Wrapper for arbitrary unit vectors
#[derive(Clone, Debug)]
pub struct ArbitraryUnitVector(pub GA3);

impl Arbitrary for ArbitraryUnitVector {
    fn arbitrary(g: &mut Gen) -> Self {
        Self(arbitrary_unit_vector(g))
    }
}

/// Wrapper for arbitrary rotors
#[derive(Clone, Debug)]
pub struct ArbitraryRotor(pub GA3);

impl Arbitrary for ArbitraryRotor {
    fn arbitrary(g: &mut Gen) -> Self {
        Self(arbitrary_rotor(g))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arbitrary_vector() {
        let mut gen = Gen::new(10);
        let v = arbitrary_vector(&mut gen);
        // Vector should only have grade 1 components
        assert!(v.get(0).abs() < 1e-10); // No scalar
        assert!(v.get(3).abs() < 1e-10); // No e12
        assert!(v.get(5).abs() < 1e-10); // No e13
        assert!(v.get(6).abs() < 1e-10); // No e23
        assert!(v.get(7).abs() < 1e-10); // No e123
    }

    #[test]
    fn test_arbitrary_unit_vector() {
        let mut gen = Gen::new(10);
        for _ in 0..10 {
            let v = arbitrary_unit_vector(&mut gen);
            let mag = v.coefficient_norm();
            assert!((mag - 1.0).abs() < 1e-10, "Unit vector magnitude: {mag}");
        }
    }

    #[test]
    fn test_arbitrary_rotor_is_unit() {
        let mut gen = Gen::new(10);
        for _ in 0..10 {
            let r = arbitrary_rotor(&mut gen);
            // A rotor should have magnitude close to 1
            let norm_sq = r.geometric_product(&r.reverse()).get(0);
            assert!((norm_sq - 1.0).abs() < 0.1, "Rotor norm squared: {norm_sq}");
        }
    }

    #[test]
    fn test_quickcheck_arbitrary() {
        // quickcheck hands properties owned values; by-value is the calling
        // convention the macro type-checks against.
        #[allow(clippy::needless_pass_by_value)]
        fn prop_magnitude_positive(v: ArbitraryVector) -> bool {
            v.0.coefficient_norm() >= 0.0
        }

        quickcheck::quickcheck(prop_magnitude_positive as fn(ArbitraryVector) -> bool);
    }
}
