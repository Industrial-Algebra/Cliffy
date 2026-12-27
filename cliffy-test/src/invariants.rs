// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Invariant types for algebraic testing
//!
//! Invariants are properties that should hold across state transformations.
//! They are categorized into three types following the Flynn philosophy:
//!
//! - **Impossible** (P = 0): Must NEVER fail
//! - **Rare** (0 < P << 1): Bounded failure probability
//! - **Emergent** (P > 0): Valid but unpredicted behaviors

use crate::error::GeometricError;
use crate::result::{InvariantCategory, InvariantTestReport, TestResult};
use amari_flynn::backend::monte_carlo::MonteCarloVerifier;
use amari_flynn::backend::smt::{
    hoeffding_obligation, precondition_obligation, SmtProofObligation,
};
use amari_flynn::contracts::VerificationResult;
use amari_flynn::statistical::bounds::hoeffding_bound;
use amari_flynn::statistical::estimators::confidence_interval;
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Reject a zero sample count at Cliffy's own boundary.
///
/// Zero samples verify nothing, so they are not a pass (0.4.0's `verify(0)`
/// returned a vacuously verified report), and amari-flynn 0.25 asserts
/// `n >= 1` deep inside its backends. This is a test-construction API: as
/// with [`RareInvariant::new`]'s bound check, an invalid count is a
/// programming error and panicking is the failure protocol.
fn require_samples(samples: usize) {
    assert!(
        samples > 0,
        "sample count must be at least 1: zero samples verify nothing (not a pass)"
    );
}

/// Trait for invariants that can be verified
pub trait Invariant {
    /// Name of the invariant
    fn name(&self) -> &str;

    /// Category of the invariant
    fn category(&self) -> InvariantCategory;

    /// Verify the invariant with a single sample
    fn verify_once(&self) -> TestResult;

    /// Verify the invariant with multiple samples
    ///
    /// # Panics
    ///
    /// Panics on a zero sample count — zero samples verify nothing, and a
    /// vacuously "verified" report would say otherwise.
    fn verify(&self, samples: usize) -> InvariantTestReport
    where
        Self: Sync,
    {
        require_samples(samples);
        let failures = AtomicUsize::new(0);
        let sample_errors: parking_lot::Mutex<Vec<GeometricError>> =
            parking_lot::Mutex::new(Vec::new());

        // Run samples in parallel
        (0..samples).into_par_iter().for_each(|_| {
            if let TestResult::Fail(error) = self.verify_once() {
                failures.fetch_add(1, Ordering::Relaxed);
                let mut errors = sample_errors.lock();
                if errors.len() < 10 {
                    // Keep at most 10 sample errors
                    errors.push(error);
                }
            }
        });

        let failure_count = failures.load(Ordering::Relaxed);
        let failure_rate = failure_count as f64 / samples as f64;

        InvariantTestReport {
            name: self.name().to_string(),
            category: self.category(),
            samples,
            failures: failure_count,
            failure_rate,
            probability_bound: None,
            verified: failure_count == 0 || self.category() == InvariantCategory::Emergent,
            sample_errors: sample_errors.into_inner(),
            confidence_interval: None,
            confidence_level: None,
        }
    }
}

/// An impossible invariant - must NEVER fail (P = 0)
///
/// Use this for properties that are mathematically guaranteed,
/// like "rotors preserve magnitude" or "geometric product is associative".
pub struct ImpossibleInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    /// Name of the invariant
    pub name: String,
    /// Verification function
    pub check: F,
}

impl<F> ImpossibleInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    /// Create a new impossible invariant
    pub fn new(name: impl Into<String>, check: F) -> Self {
        Self {
            name: name.into(),
            check,
        }
    }

    /// Export this invariant as an SMT-LIB2 proof obligation
    ///
    /// The obligation asserts that the precondition holds with probability 1.0,
    /// suitable for verification by Z3, CVC5, or other SMT solvers.
    pub fn export_smt(&self) -> SmtProofObligation {
        precondition_obligation(
            &self.name,
            format!("Impossible invariant: {} (P = 0 failure)", self.name),
            1.0,
        )
    }

    /// Verify, and cross-check the declared bound against the invariant's
    /// own check by Monte Carlo sampling.
    ///
    /// Three different things are easy to confuse here:
    ///
    /// 1. **The report** — the invariant's check, run `samples` times.
    /// 2. **The cross-check** — the same check, sampled against the declared
    ///    bound. The obligation's hold predicate is the invariant itself (a
    ///    sample holds when the check does not fail). amari-flynn 0.25
    ///    requires the caller to supply it; 0.24.1 hard-coded `|| true`,
    ///    which made this cross-check vacuous.
    /// 3. **Solving the exported SMT text** — not done. The obligation
    ///    encodes the *bound*, not the check: an always-passing and an
    ///    always-failing invariant export identical text.
    ///
    /// # Panics
    ///
    /// Panics on a zero sample count.
    pub fn verify_with_smt(&self, samples: usize) -> (InvariantTestReport, VerificationResult) {
        require_samples(samples);
        let report = self.verify(samples);
        let obligation = self.export_smt();
        let smt_result = obligation
            .verify_with_monte_carlo(|| !matches!((self.check)(), TestResult::Fail(_)), samples);
        (report, smt_result)
    }
}

impl<F> Invariant for ImpossibleInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn category(&self) -> InvariantCategory {
        InvariantCategory::Impossible
    }

    fn verify_once(&self) -> TestResult {
        (self.check)()
    }
}

/// A rare invariant - bounded failure probability (0 < P << 1)
///
/// Use this for properties that should rarely fail, like
/// "convergence within N iterations" or "floating point precision bounds".
pub struct RareInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    /// Name of the invariant
    pub name: String,
    /// Probability bound (maximum acceptable failure rate)
    pub probability_bound: f64,
    /// Verification function
    pub check: F,
}

impl<F> RareInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    /// Create a new rare invariant
    ///
    /// # Panics
    ///
    /// Panics if `probability_bound` is not in the open interval (0, 1) —
    /// a rare-event definition outside it is a programming error, and this
    /// is a test-construction API where panicking is the failure protocol.
    pub fn new(name: impl Into<String>, probability_bound: f64, check: F) -> Self {
        assert!(
            probability_bound > 0.0 && probability_bound < 1.0,
            "Probability bound must be in (0, 1)"
        );
        Self {
            name: name.into(),
            probability_bound,
            check,
        }
    }

    /// Export this invariant as an SMT-LIB2 proof obligation
    ///
    /// The obligation encodes a Hoeffding bound verification: given n samples
    /// and the probability bound, it asserts the concentration inequality holds.
    /// It encodes the *bound*, not the check — the text is the same for an
    /// always-passing and an always-failing invariant.
    ///
    /// # Panics
    ///
    /// Panics on a zero sample count.
    pub fn export_smt(&self, samples: usize) -> SmtProofObligation {
        require_samples(samples);
        hoeffding_obligation(
            &self.name,
            samples,
            self.probability_bound,
            0.05, // 95% confidence (delta = 0.05)
        )
    }

    /// Verify, and cross-check the declared bound against the invariant's
    /// own check.
    ///
    /// The cross-check is the violation-bound test of the check itself
    /// (`verify_violation_bound`), shared with the report — one sampling
    /// pass. It does NOT go through the exported obligation's Monte Carlo
    /// path: amari-flynn 0.25 routes concentration-bound obligations to a
    /// tail-bound sanity check that ignores the predicate, so an
    /// always-failing invariant came back `Verified`. Solving the exported
    /// SMT text is not done here.
    ///
    /// # What `verified` means
    ///
    /// The estimator's verdict, and nothing else: `report.verified` is
    /// `true` exactly when the returned cross-check is `Verified` — the
    /// observed failure rate's upper confidence bound lies below the
    /// declared bound. That is an empirical acceptance rule at the report's
    /// confidence level, not a proof. It is NOT the raw comparison
    /// `failure_rate < bound`: by that rule one clean sample "verified"
    /// any bound, with confidence `0.0` beside an `Inconclusive` verdict.
    /// The report and the verdict are two views of ONE sampling pass —
    /// dependent, not corroborating trials.
    ///
    /// # Panics
    ///
    /// Panics on a zero sample count.
    pub fn verify_with_smt(&self, samples: usize) -> (InvariantTestReport, VerificationResult) {
        self.probabilistic(samples)
    }

    /// Verify using Monte Carlo with a violation bound.
    ///
    /// The report's `verified` is the estimator's verdict — see
    /// [`Self::verify_with_smt`].
    ///
    /// # Panics
    ///
    /// Panics on a zero sample count.
    pub fn verify_probabilistic(&self, samples: usize) -> InvariantTestReport {
        self.probabilistic(samples).0
    }

    /// One sampling pass: the report and the Monte Carlo verdict on the
    /// declared bound.
    fn probabilistic(&self, samples: usize) -> (InvariantTestReport, VerificationResult) {
        require_samples(samples);
        let verifier = MonteCarloVerifier::new(samples);

        let failures = AtomicUsize::new(0);
        let sample_errors: parking_lot::Mutex<Vec<GeometricError>> =
            parking_lot::Mutex::new(Vec::new());

        // Monte Carlo verification of a VIOLATION bound: the predicate is
        // true when a sample fails, so the bound is on the failure
        // probability. amari-flynn 0.25 renamed the old
        // `verify_probability_bound` (audit F1: the name hid which frame
        // the bound referred to). What is preserved is the frame — the
        // predicate's polarity and the comparison direction. What is NOT
        // preserved is the estimator: 0.25 returns a different (tighter)
        // interval and can reach a different verdict on the same samples
        // (1,000 clean samples at bound 0.05: 0.24.1 `Inconclusive`, upper
        // 0.0774; 0.25 `Verified`, upper 0.0429).
        let result = verifier.verify_violation_bound(
            || {
                let test_result = (self.check)();
                if let TestResult::Fail(error) = test_result {
                    failures.fetch_add(1, Ordering::Relaxed);
                    let mut errors = sample_errors.lock();
                    if errors.len() < 10 {
                        errors.push(error);
                    }
                    true // violation: true for failures
                } else {
                    false
                }
            },
            self.probability_bound,
        );

        let failure_count = failures.load(Ordering::Relaxed);
        let failure_rate = failure_count as f64 / samples as f64;

        // `verified` is the estimator's verdict and nothing else. The raw
        // comparison `failure_rate < bound` that used to be OR-ed in let
        // one clean sample "verify" any bound — at confidence 0.0, beside an
        // `Inconclusive` verdict (round 2, R2.15).
        let verified = result == VerificationResult::Verified;

        // Compute confidence interval for the failure rate estimate
        let ci = confidence_interval(failure_count, samples, 0.95);

        // Compute confidence level from Hoeffding bound
        let epsilon = (self.probability_bound - failure_rate).abs();
        let hoeffding = hoeffding_bound(samples, epsilon);
        // Hoeffding gives P(|X̄ - μ| ≥ ε) ≤ bound, so confidence = 1 - bound
        let conf_level = (1.0 - hoeffding).clamp(0.0, 1.0);

        (
            InvariantTestReport {
                name: self.name.clone(),
                category: InvariantCategory::Rare,
                samples,
                failures: failure_count,
                failure_rate,
                probability_bound: Some(self.probability_bound),
                verified,
                sample_errors: sample_errors.into_inner(),
                confidence_interval: Some(ci),
                confidence_level: Some(conf_level),
            },
            result,
        )
    }
}

impl<F> Invariant for RareInvariant<F>
where
    F: Fn() -> TestResult + Send + Sync,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn category(&self) -> InvariantCategory {
        InvariantCategory::Rare
    }

    fn verify_once(&self) -> TestResult {
        (self.check)()
    }

    fn verify(&self, samples: usize) -> InvariantTestReport {
        self.verify_probabilistic(samples)
    }
}

/// An emergent behavior tracker - valid but unpredicted (P > 0)
///
/// Use this to track behaviors that aren't failures but are interesting
/// or unexpected. Like the ISOs in Tron, emergent behaviors are opportunities
/// for discovery.
pub struct EmergentBehavior<T, F>
where
    F: Fn(&T) + Send + Sync,
{
    /// Name of the emergent behavior
    pub name: String,
    /// Description of what this tracks
    pub description: String,
    /// Callback when behavior is observed
    pub on_observe: F,
    /// Phantom data for the type
    _phantom: std::marker::PhantomData<T>,
}

impl<T, F> EmergentBehavior<T, F>
where
    F: Fn(&T) + Send + Sync,
{
    /// Create a new emergent behavior tracker
    pub fn new(name: impl Into<String>, description: impl Into<String>, on_observe: F) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            on_observe,
            _phantom: std::marker::PhantomData,
        }
    }

    /// Record an observation of this emergent behavior
    pub fn observe(&self, data: &T) {
        (self.on_observe)(data);
    }
}

/// Registry for tracking emergent behaviors
pub struct EmergentRegistry {
    observations: parking_lot::Mutex<Vec<EmergentObservation>>,
}

/// A recorded emergent observation
#[derive(Clone, Debug)]
pub struct EmergentObservation {
    /// Name of the emergent behavior
    pub name: String,
    /// Description
    pub description: String,
    /// Timestamp of observation
    pub timestamp: std::time::Instant,
}

impl EmergentRegistry {
    /// Create a new empty registry
    #[must_use]
    pub const fn new() -> Self {
        Self {
            observations: parking_lot::Mutex::new(Vec::new()),
        }
    }

    /// Record an observation
    pub fn record(&self, name: impl Into<String>, description: impl Into<String>) {
        let mut obs = self.observations.lock();
        obs.push(EmergentObservation {
            name: name.into(),
            description: description.into(),
            timestamp: std::time::Instant::now(),
        });
    }

    /// Get all observations
    pub fn observations(&self) -> Vec<EmergentObservation> {
        self.observations.lock().clone()
    }

    /// Get count of observations
    pub fn count(&self) -> usize {
        self.observations.lock().len()
    }
}

impl Default for EmergentRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn always_failing() -> TestResult {
        TestResult::fail_with_distance(1.0, "always fails")
    }

    // Zero samples verify nothing — not a pass. Every public entry point
    // that takes a sample count refuses it with Cliffy's own contract
    // (amari-flynn 0.25 asserts deeper in; 0.4.0's `verify(0)` returned a
    // vacuously verified report).
    #[test]
    #[should_panic(expected = "zero samples verify nothing")]
    fn zero_samples_is_rejected_by_verify() {
        let _ = ImpossibleInvariant::new("x", || TestResult::Pass).verify(0);
    }

    #[test]
    #[should_panic(expected = "zero samples verify nothing")]
    fn zero_samples_is_rejected_by_impossible_verify_with_smt() {
        let _ = ImpossibleInvariant::new("x", || TestResult::Pass).verify_with_smt(0);
    }

    #[test]
    #[should_panic(expected = "zero samples verify nothing")]
    fn zero_samples_is_rejected_by_rare_verify_with_smt() {
        let _ = RareInvariant::new("x", 0.1, || TestResult::Pass).verify_with_smt(0);
    }

    #[test]
    #[should_panic(expected = "zero samples verify nothing")]
    fn zero_samples_is_rejected_by_rare_verify_probabilistic() {
        let _ = RareInvariant::new("x", 0.1, || TestResult::Pass).verify_probabilistic(0);
    }

    #[test]
    #[should_panic(expected = "zero samples verify nothing")]
    fn zero_samples_is_rejected_by_rare_export_smt() {
        let _ = RareInvariant::new("x", 0.1, || TestResult::Pass).export_smt(0);
    }

    // The rare-invariant cross-check samples the invariant's OWN check
    // against its declared bound: an always-failing invariant with bound
    // 0.1 comes back `Violated`, never `Verified` (0.4.0: `Verified`, because
    // the Hoeffding obligation's Monte Carlo path ignores the predicate).
    #[test]
    fn rare_cross_check_sees_the_invariant() {
        let failing = RareInvariant::new("Always fails", 0.1, always_failing);
        let (report, cross) = failing.verify_with_smt(1000);
        assert!(!report.verified);
        assert_eq!(report.failures, 1000);
        assert_eq!(cross, VerificationResult::Violated);

        let passing = RareInvariant::new("Always passes", 0.1, || TestResult::Pass);
        let (report, cross) = passing.verify_with_smt(1000);
        assert!(report.verified);
        assert_eq!(cross, VerificationResult::Verified);

        let impossible = ImpossibleInvariant::new("Always fails", always_failing);
        let (report, cross) = impossible.verify_with_smt(1000);
        assert!(!report.verified);
        assert_eq!(cross, VerificationResult::Violated);
    }

    // A report cannot call the bound verified on evidence that does not
    // confirm it (round 2, R2.15): one clean sample at bound 0.1 leaves the
    // 95% upper bound at 0.95 — `Inconclusive`, confidence 0. `verified` is
    // the estimator's verdict, never the raw comparison
    // `failure_rate < bound`, by which one clean sample verified ANY bound.
    #[test]
    fn rare_verified_is_the_estimators_verdict() {
        let rare = RareInvariant::new("r", 0.1, || TestResult::Pass);
        let (report, cross) = rare.verify_with_smt(1);
        assert_eq!(cross, VerificationResult::Inconclusive);
        assert_eq!(
            report.confidence_level.map(f64::to_bits),
            Some(0.0f64.to_bits())
        );
        assert!(!report.verified, "one clean sample confirms nothing");
        assert_eq!(report.verified, cross == VerificationResult::Verified);

        // And through the report-only entry point.
        assert!(!rare.verify_probabilistic(1).verified);
    }

    // The report and the cross-check share one sampling pass.
    #[test]
    fn rare_cross_check_samples_exactly_once() {
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&calls);
        let inv = RareInvariant::new("Counted", 0.1, move || {
            counter.fetch_add(1, Ordering::Relaxed);
            TestResult::Pass
        });
        let _ = inv.verify_with_smt(1000);
        assert_eq!(calls.load(Ordering::Relaxed), 1000);
    }

    #[test]
    fn test_impossible_invariant_pass() {
        let inv = ImpossibleInvariant::new("Always passes", || TestResult::Pass);
        let report = inv.verify(100);
        assert!(report.verified);
        assert_eq!(report.failures, 0);
    }

    #[test]
    fn test_impossible_invariant_fail() {
        let inv = ImpossibleInvariant::new("Always fails", || {
            TestResult::fail_with_distance(1.0, "Intentional failure")
        });
        let report = inv.verify(10);
        assert!(!report.verified);
        assert_eq!(report.failures, 10);
    }

    #[test]
    fn test_rare_invariant() {
        use rand::RngExt;

        // Invariant that fails ~10% of the time
        let inv = RareInvariant::new(
            "Rarely fails",
            0.2, // Allow up to 20% failure rate
            || {
                let mut rng = rand::rng();
                if rng.random::<f64>() < 0.1 {
                    TestResult::fail_with_distance(0.1, "Random failure")
                } else {
                    TestResult::Pass
                }
            },
        );

        let report = inv.verify(1000);
        // Should be verified since actual rate (~10%) < bound (20%)
        assert!(report.verified);
    }

    #[test]
    fn test_emergent_registry() {
        let registry = EmergentRegistry::new();
        registry.record("test", "A test observation");
        registry.record("test2", "Another observation");

        assert_eq!(registry.count(), 2);
        let obs = registry.observations();
        assert_eq!(obs[0].name, "test");
        assert_eq!(obs[1].name, "test2");
    }

    #[test]
    fn test_impossible_export_smt() {
        let inv = ImpossibleInvariant::new("Magnitude non-negative", || TestResult::Pass);
        let obligation = inv.export_smt();
        let smt_output = obligation.to_smtlib2();

        assert!(smt_output.contains("Magnitude non-negative"));
        assert_ne!(smt_output, "");
    }

    #[test]
    fn test_impossible_verify_with_smt() {
        let inv = ImpossibleInvariant::new("Always passes", || TestResult::Pass);
        let (report, smt_result) = inv.verify_with_smt(100);

        assert!(report.verified);
        assert_eq!(report.failures, 0);
        // SMT cross-verification should not report a violation
        assert_ne!(smt_result, VerificationResult::Violated);
    }

    #[test]
    fn test_rare_export_smt() {
        let inv = RareInvariant::new("Rarely fails", 0.1, || TestResult::Pass);
        let obligation = inv.export_smt(1000);
        let smt_output = obligation.to_smtlib2();

        assert!(smt_output.contains("Rarely fails"));
        assert_ne!(smt_output, "");
    }

    #[test]
    fn test_rare_verify_with_smt() {
        use rand::RngExt;

        let inv = RareInvariant::new("Bounded failure", 0.2, || {
            let mut rng = rand::rng();
            if rng.random::<f64>() < 0.05 {
                TestResult::fail_with_distance(0.1, "Random failure")
            } else {
                TestResult::Pass
            }
        });

        let (report, _smt_result) = inv.verify_with_smt(500);
        assert!(report.verified);
    }

    #[test]
    fn test_rare_confidence_interval() {
        let inv = RareInvariant::new("Test CI", 0.5, || TestResult::Pass);
        let report = inv.verify_probabilistic(1000);

        // Should have confidence interval populated
        assert!(report.confidence_interval.is_some());
        let (lower, upper) = report.confidence_interval.unwrap();
        assert!(lower <= upper);
        // Since no failures, lower bound should be near 0
        assert!(lower >= 0.0);

        // Should have confidence level populated
        assert!(report.confidence_level.is_some());
        let conf = report.confidence_level.unwrap();
        assert!((0.0..=1.0).contains(&conf));
    }
}
