// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! WASM bindings for cliffy-protocols distributed state types.
//!
//! This module exposes the Phase 1 sound floor to JavaScript: the
//! [`ObservationSet`] G-Set CRDT (merge is set union), its deterministic
//! projections (`scalarMean`, `vectorMean`, `rotorConsensus` — the Markley
//! eigen-mean), and vector clocks.
//!
//! # Example
//!
//! ```javascript
//! import { ObservationSet, generateNodeId } from '@industrialalgebra/cliffy-core';
//!
//! const nodeA = generateNodeId();
//! const nodeB = generateNodeId();
//!
//! const left = new ObservationSet();
//! left.observeScalar(nodeA, 0, 5.0);
//!
//! const right = new ObservationSet();
//! right.observeScalar(nodeB, 0, 10.0);
//!
//! left.merge(right);            // union — both observations survive
//! console.log(left.scalarMean()); // 7.5 — the exact mean, never annihilated
//! ```

use cliffy_protocols::{
    Observation as CoreObservation, ObservationSet as CoreObservationSet,
    RotorObservation as CoreRotorObservation, VectorClock as CoreVectorClock,
    VectorObservation as CoreVectorObservation,
};
use js_sys::{Array, Object, Reflect};
use uuid::Uuid;
use wasm_bindgen::prelude::*;

/// A vector clock for tracking causality in distributed systems.
///
/// Vector clocks provide a partial ordering of events across distributed nodes,
/// enabling detection of concurrent operations and causal dependencies.
///
/// # JavaScript Example
///
/// ```javascript
/// const clock1 = new VectorClock();
/// const clock2 = new VectorClock();
///
/// const nodeA = crypto.randomUUID();
/// const nodeB = crypto.randomUUID();
///
/// clock1.tick(nodeA);  // {nodeA: 1}
/// clock2.tick(nodeB);  // {nodeB: 1}
///
/// console.log(clock1.concurrent(clock2)); // true - neither happened before the other
///
/// clock1.update(clock2);  // {nodeA: 1, nodeB: 1}
/// clock1.tick(nodeA);     // {nodeA: 2, nodeB: 1}
///
/// console.log(clock2.happensBefore(clock1)); // true
/// ```
#[wasm_bindgen]
pub struct VectorClock {
    inner: CoreVectorClock,
}

#[wasm_bindgen]
impl VectorClock {
    /// Create a new empty vector clock.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: CoreVectorClock::new(),
        }
    }

    /// Increment the clock for this node.
    ///
    /// This should be called before sending a message or performing a local operation.
    /// # Errors
    ///
    /// Returns a `JsValue` when the node ID is not a valid UUID.
    #[wasm_bindgen]
    pub fn tick(&mut self, node_id: &str) -> Result<(), JsValue> {
        let uuid = Uuid::parse_str(node_id)
            .map_err(|e| JsValue::from_str(&format!("Invalid UUID: {e}")))?;
        self.inner.tick(uuid);
        Ok(())
    }

    /// Update this clock with values from another clock.
    ///
    /// This should be called when receiving a message from another node.
    #[wasm_bindgen]
    pub fn update(&mut self, other: &Self) {
        self.inner.update(&other.inner);
    }

    /// Check if this clock happens-before another clock.
    ///
    /// Returns true if all events in this clock happened before or at the same
    /// time as events in the other clock, and at least one event happened strictly before.
    #[wasm_bindgen(js_name = happensBefore)]
    #[must_use]
    pub fn happens_before(&self, other: &Self) -> bool {
        self.inner.happens_before(&other.inner)
    }

    /// Check if this clock is concurrent with another clock.
    ///
    /// Returns true if neither clock happens-before the other.
    /// Concurrent events may conflict and require resolution.
    #[wasm_bindgen]
    #[must_use]
    pub fn concurrent(&self, other: &Self) -> bool {
        self.inner.concurrent(&other.inner)
    }

    /// Merge two clocks, taking the maximum of each component.
    ///
    /// Returns a new clock representing the combined knowledge of both clocks.
    #[wasm_bindgen]
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        Self {
            inner: self.inner.merge(&other.inner),
        }
    }

    /// Get the clock as a JavaScript object {nodeId: timestamp, ...}.
    #[wasm_bindgen(js_name = toObject)]
    #[must_use]
    pub fn to_object(&self) -> Object {
        let obj = Object::new();
        for (uuid, time) in &self.inner.clocks {
            let _ = Reflect::set(&obj, &uuid.to_string().into(), &(*time as f64).into());
        }
        obj
    }

    /// Get the time for a specific node.
    /// # Errors
    ///
    /// Returns a `JsValue` when the node ID is not a valid UUID.
    #[wasm_bindgen(js_name = getTime)]
    pub fn get_time(&self, node_id: &str) -> Result<u32, JsValue> {
        let uuid = Uuid::parse_str(node_id)
            .map_err(|e| JsValue::from_str(&format!("Invalid UUID: {e}")))?;
        Ok(*self.inner.clocks.get(&uuid).unwrap_or(&0) as u32)
    }
}

impl Default for VectorClock {
    fn default() -> Self {
        Self::new()
    }
}

/// A grow-only set of attributed observations — the sound CRDT floor.
///
/// Merge is plain set union (associative, commutative, idempotent);
/// consensus values are deterministic projections over the set: equal
/// sets produce identical values on every replica.
///
/// Sequence numbers are per-participant (`(nodeId, seq)` is the canonical
/// key) — two nodes' first observations coexist instead of colliding.
#[wasm_bindgen]
pub struct ObservationSet {
    inner: CoreObservationSet,
}

#[wasm_bindgen]
impl ObservationSet {
    /// Create an empty observation set.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: CoreObservationSet::new(),
        }
    }

    /// Observe a scalar value as the given participant.
    ///
    /// # Errors
    ///
    /// Returns a `JsValue` when `node_id` is not a valid UUID or `seq` is
    /// not a non-negative integer.
    #[wasm_bindgen(js_name = observeScalar)]
    pub fn observe_scalar(&mut self, node_id: &str, seq: f64, value: f64) -> Result<(), JsValue> {
        let observation =
            CoreObservation::new_scalar(parse_uuid(node_id)?, f64_to_seq(seq)?, value);
        self.inner.insert(observation);
        Ok(())
    }

    /// Observe a 3D position as the given participant.
    ///
    /// # Errors
    ///
    /// Returns a `JsValue` when `node_id` is not a valid UUID or `seq` is
    /// not a non-negative integer.
    #[wasm_bindgen(js_name = observeVector)]
    pub fn observe_vector(
        &mut self,
        node_id: &str,
        seq: f64,
        x: f64,
        y: f64,
        z: f64,
    ) -> Result<(), JsValue> {
        let observation = CoreObservation::new_vector(
            parse_uuid(node_id)?,
            f64_to_seq(seq)?,
            CoreVectorObservation { x, y, z },
        );
        self.inner.insert(observation);
        Ok(())
    }

    /// Observe an orientation (quaternion `w, x, y, z`; normalized
    /// internally) as the given participant.
    ///
    /// # Errors
    ///
    /// Returns a `JsValue` when `node_id` is not a valid UUID, `seq` is
    /// not a non-negative integer, or the quaternion is degenerate: the
    /// zero quaternion, a non-finite component, or a computed norm below
    /// `1e-12`. A finite nonzero quaternion is a rotation at any scale —
    /// components as large as `f64::MAX` are accepted, and `(0, MAX, MAX,
    /// 0)` is a 180° turn (review round 3, R3.15: this said they were
    /// refused).
    #[wasm_bindgen(js_name = observeRotor)]
    pub fn observe_rotor(
        &mut self,
        node_id: &str,
        seq: f64,
        w: f64,
        x: f64,
        y: f64,
        z: f64,
    ) -> Result<(), JsValue> {
        let unit = validate_rotor(w, x, y, z).map_err(JsValue::from_str)?;
        let observation = CoreObservation::new_rotor(parse_uuid(node_id)?, f64_to_seq(seq)?, unit);
        self.inner.insert(observation);
        Ok(())
    }

    /// Union-merge another set into this one. Returns `true` if anything
    /// changed. This is the entire CRDT — nothing can annihilate.
    #[wasm_bindgen]
    pub fn merge(&mut self, other: &Self) -> bool {
        self.inner.merge(&other.inner)
    }

    /// Number of observations.
    #[wasm_bindgen]
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the set is empty.
    #[wasm_bindgen(js_name = isEmpty)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Deterministic scalar consensus: the arithmetic mean of every scalar
    /// observation. `null` when the set holds no scalars.
    #[wasm_bindgen(js_name = scalarMean)]
    #[must_use]
    pub fn scalar_mean(&self) -> Option<f64> {
        cliffy_protocols::scalar_mean(&self.inner)
    }

    /// Deterministic vector consensus: componentwise mean. `null` when the
    /// set holds no vectors.
    #[wasm_bindgen(js_name = vectorMean)]
    #[must_use]
    pub fn vector_mean(&self) -> Option<Array> {
        cliffy_protocols::vector_mean(&self.inner).map(|v| {
            let arr = Array::new();
            arr.push(&v.x.into());
            arr.push(&v.y.into());
            arr.push(&v.z.into());
            arr
        })
    }

    /// Deterministic orientation consensus (Markley chordal-L2 eigen-mean)
    /// as `[w, x, y, z]`. `null` when the set holds no usable rotors.
    #[wasm_bindgen(js_name = rotorConsensus)]
    #[must_use]
    pub fn rotor_consensus(&self) -> Option<Array> {
        cliffy_protocols::rotor_consensus(&self.inner).map(|r| {
            let arr = Array::new();
            arr.push(&r.w.into());
            arr.push(&r.x.into());
            arr.push(&r.y.into());
            arr.push(&r.z.into());
            arr
        })
    }
}

impl Default for ObservationSet {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_uuid(node_id: &str) -> Result<Uuid, JsValue> {
    Uuid::parse_str(node_id).map_err(|e| JsValue::from_str(&format!("Invalid UUID: {e}")))
}

/// f64 → u64 seq with integral-value validation (JS numbers only);
/// `None` = invalid. Pure — testable on non-wasm hosts.
fn validate_seq(seq: f64) -> Option<u64> {
    if !(0.0..=9.007_199_254_740_992e15).contains(&seq) || seq.fract() != 0.0 {
        return None;
    }
    Some(seq as u64)
}

fn f64_to_seq(seq: f64) -> Result<u64, JsValue> {
    validate_seq(seq)
        .ok_or_else(|| JsValue::from_str(&format!("seq must be a non-negative integer, got {seq}")))
}

/// f64 quadruple → unit rotor observation, or the reason it is refused.
///
/// Refuses what `RotorObservation::is_degenerate` says carries no
/// rotation: a non-finite component, the zero quaternion, or a computed
/// norm below the `1e-12` floor — the floor is on the norm as binary64
/// computes it. A finite nonzero quaternion is a rotation at
/// any scale and is normalized robustly — `(0, MAX, MAX, 0)` is a 180°
/// turn, where dividing by its naive norm (`inf`) used to record four
/// zeros. Pure — testable on non-wasm hosts.
fn validate_rotor(w: f64, x: f64, y: f64, z: f64) -> Result<CoreRotorObservation, &'static str> {
    if ![w, x, y, z].iter().all(|c| c.is_finite()) {
        return Err("non-normalizable rotor: non-finite component");
    }
    CoreRotorObservation { w, x, y, z }
        .as_unit()
        .ok_or("degenerate rotor: zero, or norm below 1e-12")
}

/// Generate a random UUID suitable for use as a node ID.
#[wasm_bindgen(js_name = generateNodeId)]
#[must_use]
pub fn generate_node_id() -> String {
    Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The JsValue-binding tests below need a JS runtime. Without this the
    // wasm-bindgen runner skips the whole lib target in browser mode ("only
    // configured to run in node.js") — and `wasm-pack test --node` skips the
    // `run_in_browser` integration suite instead. With it, CI's browser
    // steps run both targets.
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

    #[test]
    fn test_vector_clock_wasm() {
        let mut clock = VectorClock::new();
        let node_id = Uuid::new_v4().to_string();
        clock.tick(&node_id).unwrap();
        assert_eq!(clock.get_time(&node_id).unwrap(), 1);
    }

    #[test]
    fn test_observation_set_no_annihilation() {
        // The wasm-level oracle for the February failure: two first
        // observations merge; the mean is the exact arithmetic mean —
        // where the old CRDT annihilated to zero and collided ids at 0.
        let a = Uuid::new_v4().to_string();
        let b = Uuid::new_v4().to_string();

        let mut left = ObservationSet::new();
        left.observe_scalar(&a, 0.0, 5.0).unwrap();
        let mut right = ObservationSet::new();
        right.observe_scalar(&b, 0.0, 10.0).unwrap();

        assert!(left.merge(&right));
        assert_eq!(left.len(), 2, "both first observations coexist");
        assert!((left.scalar_mean().unwrap() - 7.5).abs() < 1e-12);
    }

    #[test]
    fn test_rotor_validation_is_pure() {
        // A finite nonzero quaternion is a rotation at any scale.
        let turn = validate_rotor(0.0, f64::MAX, f64::MAX, 0.0).expect("a 180-degree turn");
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for got in [turn.x, turn.y] {
            assert!((got - half).abs() <= 2.0 * f64::EPSILON, "{got} vs {half}");
        }
        assert_eq!([turn.w, turn.z], [0.0, 0.0]);
        let unit = validate_rotor(0.0, 1e-11, 0.0, 0.0).expect("above the floor");
        assert_eq!([unit.w, unit.x, unit.y, unit.z], [0.0, 1.0, 0.0, 0.0]);
        // What carries no rotation is refused, each with its reason.
        assert_eq!(
            validate_rotor(f64::NAN, 0.0, 0.0, 1.0).unwrap_err(),
            "non-normalizable rotor: non-finite component"
        );
        assert_eq!(
            validate_rotor(0.0, f64::INFINITY, 0.0, 0.0).unwrap_err(),
            "non-normalizable rotor: non-finite component"
        );
        assert_eq!(
            validate_rotor(0.0, 0.0, 0.0, 0.0).unwrap_err(),
            "degenerate rotor: zero, or norm below 1e-12"
        );
        assert_eq!(
            validate_rotor(0.0, 1e-13, 0.0, 0.0).unwrap_err(),
            "degenerate rotor: zero, or norm below 1e-12"
        );
    }

    // The wire ingress refuses what carries no rotation (non-finite, zero,
    // below the floor) and records nothing for it; a large-scale rotation is
    // normalized, not turned into zeros.
    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn observe_rotor_refuses_a_non_normalizable_rotor() {
        let a = Uuid::new_v4().to_string();
        let mut set = ObservationSet::new();
        assert!(set.observe_rotor(&a, 1.0, f64::NAN, 0.0, 0.0, 1.0).is_err());
        assert!(set
            .observe_rotor(&a, 2.0, 0.0, f64::INFINITY, 0.0, 0.0)
            .is_err());
        assert!(set.observe_rotor(&a, 3.0, 0.0, 0.0, 0.0, 0.0).is_err());
        assert_eq!(set.len(), 0, "a refused rotor is never recorded");
        set.observe_rotor(&a, 0.0, 0.0, f64::MAX, f64::MAX, 0.0)
            .expect("a 180-degree turn, at any scale");
        assert_eq!(set.len(), 1);
    }

    // js_sys::Array — browser only. `#[wasm_bindgen_test]`, not `#[test]`:
    // the runner does not register plain tests (this one never ran either).
    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn test_observation_set_rotor_consensus() {
        let a = Uuid::new_v4().to_string();
        let mut set = ObservationSet::new();
        set.observe_rotor(&a, 0.0, 1.0, 0.0, 0.0, 0.0)
            .expect("identity");
        // 90° about x: (cos 45°, sin 45°, 0, 0). The Markley mean of the
        // identity and a 90° turn is unique — 22.5° about x. (This test
        // used a 180° turn, where `M = diag(1, 1, 0, 0)` has a double
        // eigenvalue and *any* `(a, b, 0, 0)` is a mean; it expected one
        // particular tie-break. It had never run: plain `#[test]`.)
        let half = std::f64::consts::FRAC_1_SQRT_2;
        set.observe_rotor(&a, 1.0, half, half, 0.0, 0.0)
            .expect("90 degrees about x");
        let consensus = set.rotor_consensus().expect("consensus exists");
        let w: f64 = consensus.get(0).as_f64().unwrap();
        let x: f64 = consensus.get(1).as_f64().unwrap();
        let eighth = std::f64::consts::FRAC_PI_8;
        assert!((w - eighth.cos()).abs() < 1e-9, "w = {w}");
        assert!((x - eighth.sin()).abs() < 1e-9, "x = {x}");
    }

    #[test]
    fn test_seq_validation_is_pure() {
        // (JsValue errors cannot be constructed off-wasm; the validators
        // are pure and tested directly — the wasm-pack suite exercises the
        // Result boundary in-browser.)
        assert_eq!(validate_seq(0.0), Some(0));
        assert_eq!(validate_seq(42.0), Some(42));
        assert_eq!(validate_seq(-1.0), None);
        assert_eq!(validate_seq(0.5), None);
        assert!(Uuid::parse_str("not-a-uuid").is_err());
    }
}
