//! The `(A, B)` pair encoding documents that A's e1 component goes to the
//! e2 blade and B's e1 component to the e3 blade. In amari-core's canonical
//! grade-then-index coefficient order (`[1, e1, e2, e12, e3, e13, e23,
//! e123]`, verified against `Vector::from_components` and
//! `Bivector::from_components` in Thue), e3 is index 4 — but the writer
//! wrote index 3, which is e12. Scalar-only pairs never noticed (their e1
//! component is zero); any grade-1-bearing value would collide with the
//! e12 slot, and the round-trip "passed" only because writer and reader
//! shared the same mislabelling (an agreement oracle, not a value oracle).

use cliffy_core::geometric::{FromGeometric, IntoGeometric};

/// A probe type carrying a scalar AND an e1 component, so the pair
/// encoder's grade-1 routing is actually exercised.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ScalarE1(f64, f64);

impl IntoGeometric for ScalarE1 {
    fn into_geometric(self) -> cliffy_core::geometric::GA3 {
        let mut mv = cliffy_core::geometric::GA3::scalar(self.0);
        mv.set(1, self.1);
        mv
    }
}

impl FromGeometric for ScalarE1 {
    fn from_geometric(mv: &cliffy_core::geometric::GA3) -> Self {
        Self(mv.get(0), mv.get(1))
    }
}

#[test]
fn pair_encoding_routes_e1_components_to_e2_and_e3() {
    let a = ScalarE1(10.0, 1.0);
    let b = ScalarE1(20.0, 2.0);
    let mv = (a, b).into_geometric();

    // Exact slot assertions: these coefficients are written verbatim, so
    // bit identity (not tolerance) is the contract.
    #[allow(clippy::float_cmp)]
    {
        assert_eq!(
            mv.get(4).to_bits(),
            2.0f64.to_bits(),
            "B's e1 must occupy e3 (index 4)"
        );
        assert_eq!(
            mv.get(3).to_bits(),
            0.0f64.to_bits(),
            "e12 (index 3) must stay empty"
        );
        assert_eq!(
            mv.get(2).to_bits(),
            1.0f64.to_bits(),
            "A's e1 occupies e2 (index 2)"
        );
    }

    // Value oracle: the pair decodes to exactly what went in.
    let back: (ScalarE1, ScalarE1) = <(ScalarE1, ScalarE1)>::from_geometric(&mv);
    assert_eq!(back, (a, b));
}

#[test]
fn scalar_pair_round_trip_still_works() {
    let pair = (2.0_f64, 3.0_f64);
    let back: (f64, f64) = <(f64, f64)>::from_geometric(&pair.into_geometric());
    assert_eq!(back, pair);
}
