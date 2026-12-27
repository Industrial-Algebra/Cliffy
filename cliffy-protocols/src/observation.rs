// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! `ObservationSet` — the sound CRDT floor (salvage plan Phase 1).
//!
//! The CRDT **is** the set: a grow-only set of attributed observations whose
//! merge is plain union. Union is associative, commutative, and idempotent by
//! construction — convergence is trivial, never aspirational.
//!
//! The geometry is a **deterministic projection** over the set (see
//! [`crate::projection`]): equal sets ⇒ bit-identical consensus values on
//! every replica. Consensus is never merge state.
//!
//! # Determinism contract
//!
//! - Observations iterate in canonical key order (`participant_id`, `seq`)
//!   (`BTreeMap` — no `HashMap` anywhere in the set).
//! - Projections fold sequentially; float summation order is part of the
//!   wire contract.
//!
//! # Example
//!
//! ```
//! use cliffy_protocols::{Observation, ObservationSet};
//! use uuid::Uuid;
//!
//! let a = Uuid::new_v4();
//! let b = Uuid::new_v4();
//!
//! let mut replica_a = ObservationSet::new();
//! replica_a.insert(Observation::new_scalar(a, 0, 5.0));
//!
//! let mut replica_b = ObservationSet::new();
//! replica_b.insert(Observation::new_scalar(b, 0, 10.0));
//! replica_a.merge(&replica_b);
//!
//! // Both first-observations coexist — participant-scoped keys never collide.
//! assert_eq!(replica_a.len(), 2);
//! ```

use amari_core::Rotor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::vector_clock::VectorClock;

/// Capability grant reference. Opaque in Phase 1; Phase 2 (Schubert gating)
/// gives it capability semantics — observations carry it now so the wire
/// format does not change later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct GrantRef(pub Uuid);

/// Orientation observation payload: a unit quaternion — the Cl⁺(3,0,0)
/// rotor, componentwise.
///
/// Convention: standard Hamilton quaternion `(w, x, y, z)`, right-handed.
/// Plain `f64` fields keep the merge/projection domain deterministic and
/// serde-native (amari 0.23's `Rotor` has neither `Serialize` nor a
/// coefficient constructor — see the Phase 1 plan, "design adjustment").
/// Convert for *applying* the rotation with [`RotorObservation::to_amari_rotor`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RotorObservation {
    /// Scalar (cosine) part.
    pub w: f64,
    /// Rotation-axis × sin(θ/2), x component.
    pub x: f64,
    /// Rotation-axis × sin(θ/2), y component.
    pub y: f64,
    /// Rotation-axis × sin(θ/2), z component.
    pub z: f64,
}

impl RotorObservation {
    /// The identity rotor (no rotation).
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    /// Euclidean (chordal) inner product with another rotor observation.
    ///
    /// Negative dot means the two represent the *same* rotation on opposite
    /// hemispheres of the double cover — projections canonicalize this away
    /// before any aggregation.
    #[must_use]
    pub fn dot(&self, other: &Self) -> f64 {
        self.w * other.w + self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Euclidean norm.
    ///
    /// Computed as `sqrt(⟨q, q⟩)`: it overflows for components above
    /// roughly `1e154` and underflows to `0` below roughly `1e-162`. The
    /// parity fixtures pin this formula on ordinary inputs; the guards
    /// built on it are in [`Self::is_degenerate`].
    #[must_use]
    pub fn norm(&self) -> f64 {
        self.dot(self).sqrt()
    }

    /// Whether a consumer that normalizes must skip this observation: its
    /// norm is below the `1e-12` normalization floor, or is not finite.
    ///
    /// Finite components do not make a quaternion normalizable. `(0, MAX,
    /// MAX, 0)` has norm `inf` — dividing by it yields four zeros, and the
    /// consensus then returned the identity rotor from an observation that
    /// carries no rotation. A NaN or infinite component gives a NaN norm
    /// and would poison the consensus. The consensus, the wire ingress and
    /// the result normalization all skip on this predicate — "degenerate:
    /// skip, never fabricate".
    #[must_use]
    pub fn is_degenerate(&self) -> bool {
        let norm = self.norm();
        !norm.is_finite() || norm < 1e-12
    }

    /// Convert to an amari `Rotor<3,0,0>` for applying rotations.
    ///
    /// Goes through axis–angle and amari's own `from_axis_angle`, so the
    /// result may differ from the exact coefficients by a few ulps — a
    /// deterministic function of the input, which is all the projection
    /// contract requires. Near-identity observations (`|sin(θ/2)|` below
    /// `1e-12`) map to the identity rotor.
    ///
    /// `None` for an observation that is not a convertible rotor: a
    /// non-finite component, or an axis that is not normalizable (its
    /// length `inf`, or below `1e-12` while `|sin(θ/2)|` is not). The
    /// conversion never fabricates a rotor — a caller that wants the former
    /// identity fallback writes `.unwrap_or_else(Rotor::identity)`.
    #[must_use]
    pub fn to_amari_rotor(&self) -> Option<Rotor<3, 0, 0>> {
        if ![self.w, self.x, self.y, self.z]
            .iter()
            .all(|c| c.is_finite())
        {
            return None;
        }
        let w = self.w.clamp(-1.0, 1.0);
        let half_angle = w.acos();
        let sin_half = half_angle.sin();
        if sin_half < 1e-12 {
            return Some(Rotor::identity());
        }
        let s = self.x.hypot(self.y).hypot(self.z);
        if !s.is_finite() || s < 1e-12 {
            return None;
        }
        // `scale = sin_half / s` is at most `1e12`, and `|x| <= s`, so the
        // scaled axis is finite with magnitude `sin_half <= 1`.
        let scale = sin_half / s;
        Rotor::from_axis_angle(
            &amari_core::Vector::from_components(self.x * scale, self.y * scale, self.z * scale),
            2.0 * half_angle,
        )
        .ok()
    }
}

/// Position/displacement observation payload: a 3-vector, componentwise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VectorObservation {
    /// x component.
    pub x: f64,
    /// y component.
    pub y: f64,
    /// z component.
    pub z: f64,
}

impl VectorObservation {
    /// Convert to an amari typed vector.
    #[must_use]
    pub fn to_amari_vector(&self) -> amari_core::Vector<3, 0, 0> {
        amari_core::Vector::from_components(self.x, self.y, self.z)
    }
}

/// The value a participant observed. Payloads are plain data: the merge
/// never interprets them, projections do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ObservationPayload {
    /// Scalar state (counters, dials, levels) — componentwise floor.
    Scalar(f64),
    /// Position/displacement — componentwise floor.
    Vector(VectorObservation),
    /// Orientation — manifold (Markley eigen-mean) projection.
    Rotor(RotorObservation),
}

/// Cross-runtime sequence bound: `seq <= 2^53 − 1` when an
/// `ObservationSet` travels to or from the TypeScript port.
///
/// f64 cannot represent larger integers, and JSON wire through a JS
/// runtime would silently collide distinct keys (PR #342 review round 1).
/// The bound is enforced AT THE WIRE — tsukoshi throws `RangeError` at
/// ingestion, and `ObservationSet::from_json_str` returns
/// `WireError::OutOfDomain`. Native serde and the constructors keep the
/// full u64 domain (Rust-only persistence is unbounded; round 3).
pub const MAX_CROSS_RUNTIME_SEQ: u64 = (1 << 53) - 1;

/// One attributed observation, canonically identified by
/// `(participant_id, seq)` — the participant-scoped identity whose absence
/// (len()-minted u64 ids) caused the old design's cross-replica collisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    /// Observing participant — scopes the sequence number.
    pub participant_id: Uuid,
    /// Per-participant monotonic sequence (the participant assigns it).
    pub seq: u64,
    /// Causal context at observation time (the surviving `VectorClock`).
    pub clock: VectorClock,
    /// What was observed.
    pub payload: ObservationPayload,
    /// Provenance grant (Phase 2 capability gating); `None` = ungated.
    pub grant_ref: Option<GrantRef>,
}

impl Observation {
    /// A scalar observation with an empty clock.
    #[must_use]
    pub fn new_scalar(participant_id: Uuid, seq: u64, value: f64) -> Self {
        Self {
            participant_id,
            seq,
            clock: VectorClock::new(),
            payload: ObservationPayload::Scalar(value),
            grant_ref: None,
        }
    }

    /// A rotor observation with an empty clock.
    #[must_use]
    pub fn new_rotor(participant_id: Uuid, seq: u64, rotor: RotorObservation) -> Self {
        Self {
            participant_id,
            seq,
            clock: VectorClock::new(),
            payload: ObservationPayload::Rotor(rotor),
            grant_ref: None,
        }
    }

    /// A vector observation with an empty clock.
    #[must_use]
    pub fn new_vector(participant_id: Uuid, seq: u64, vector: VectorObservation) -> Self {
        Self {
            participant_id,
            seq,
            clock: VectorClock::new(),
            payload: ObservationPayload::Vector(vector),
            grant_ref: None,
        }
    }

    /// Attach a grant reference (builder-style).
    #[must_use]
    pub fn with_grant(mut self, grant: GrantRef) -> Self {
        self.grant_ref = Some(grant);
        self
    }

    /// This observation's canonical key.
    #[must_use]
    pub fn key(&self) -> ObservationKey {
        (self.participant_id, self.seq)
    }
}

/// Canonical identity of an observation: participant-scoped, globally unique
/// without coordination.
pub type ObservationKey = (Uuid, u64);

/// Grow-only set of attributed observations (G-Set semantics).
///
/// Merge is plain set union — associative, commutative, idempotent by
/// construction. The consensus value is a deterministic projection over the
/// set ([`crate::projection`]), computed on demand; it is never merge state.
///
/// # Domain invariant
///
/// `(participant_id, seq)` **uniquely determines** an observation: a
/// participant assigns seq monotonically, so two observations sharing a key
/// are re-deliveries of the same event and must be identical. The property
/// laws (commutativity, associativity) hold for well-formed sets; a
/// same-key-different-payload input is a malformed/Byzantine delivery
/// outside the contract (merge keeps the first-seen payload — deterministic,
/// but no ordering law is promised for that input class).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObservationSet {
    observations: BTreeMap<ObservationKey, Observation>,
}

// Wire format: a JSON array of observations in canonical key order. (A
// BTreeMap<(Uuid, u64), _> cannot serialize as a JSON object — tuple keys
// are not strings — and the array keeps iteration order canonical on the
// wire. Deserialization reinserts into the map, re-sorting canonically;
// duplicate keys resolve last-wins, a deterministic function of the array.)
/// Wire ingestion errors for the cross-runtime entry points.
#[derive(Debug)]
pub enum WireError {
    /// Malformed JSON or schema mismatch.
    Json(serde_json::Error),
    /// seq or a clock counter exceeded `MAX_CROSS_RUNTIME_SEQ` (2^53 − 1) —
    /// the shared cross-runtime integer domain (f64-exact bound; the TS
    /// port rejects the same inputs).
    OutOfDomain,
}

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "wire JSON error: {e}"),
            Self::OutOfDomain => write!(
                f,
                "seq/clock counter exceeds MAX_CROSS_RUNTIME_SEQ (2^53 - 1)"
            ),
        }
    }
}

impl std::error::Error for WireError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::OutOfDomain => None,
        }
    }
}

impl Serialize for ObservationSet {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serde::Serialize::serialize(&self.observations.values().collect::<Vec<_>>(), serializer)
    }
}

impl<'de> Deserialize<'de> for ObservationSet {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let observations = Vec::<Observation>::deserialize(deserializer)?;
        let mut set = Self::new();
        // Native serde is the Rust persistence domain: full u64 seq and
        // clock counters round-trip unchanged. The cross-runtime bound is
        // enforced at the WIRE entry points (`from_json_str`), not here —
        // validating here made Rust-only serialization unable to reload
        // (PR #342 review round 3).
        for observation in observations {
            set.observations.insert(observation.key(), observation);
        }
        Ok(set)
    }
}

impl ObservationSet {
    /// The empty set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            observations: BTreeMap::new(),
        }
    }

    /// Serialize to canonical wire JSON text — the supported cross-runtime
    /// wire format (canonical key order, correctly-rounded floats via the
    /// crate's `serde_json/float_roundtrip` dependency).
    ///
    /// The emitter validates the same domain the ingest path enforces: a
    /// set carrying seq or clock counters beyond `MAX_CROSS_RUNTIME_SEQ`
    /// (constructible natively — Rust-only flows keep full u64) is refused
    /// rather than emitted, since its own `from_json_str` (and the TS
    /// port) would reject the output. Native serde `Serialize` remains
    /// unrestricted for Rust-only persistence.
    ///
    /// # Errors
    ///
    /// `WireError::OutOfDomain` when a seq or clock counter exceeds
    /// `MAX_CROSS_RUNTIME_SEQ`; `WireError::Json` on serialization failure
    /// (not expected for this type, but the `Result` keeps the API honest).
    pub fn to_json_string(&self) -> Result<String, WireError> {
        for observation in self.observations.values() {
            if observation.seq > MAX_CROSS_RUNTIME_SEQ
                || observation
                    .clock
                    .clocks
                    .values()
                    .any(|&c| c > MAX_CROSS_RUNTIME_SEQ)
            {
                return Err(WireError::OutOfDomain);
            }
        }
        serde_json::to_string(self).map_err(WireError::Json)
    }

    /// Parse the cross-runtime wire — the SUPPORTED ingestion path, twin
    /// of tsukoshi's `ObservationSet.fromWireJson`.
    ///
    /// Two guarantees over raw serde:
    /// - **bit-faithful floats** (this crate's `serde_json` builds with
    ///   `float_roundtrip`; a consumer parsing the wire with their own
    ///   default `serde_json` can misround — use this entry point);
    /// - **domain validation**: seq and clock counters must satisfy the
    ///   cross-runtime bound (`MAX_CROSS_RUNTIME_SEQ`, 2^53 − 1) — the TS
    ///   port throws `RangeError` on the same inputs. Native serde
    ///   (`Deserialize`) remains the Rust-only persistence domain and
    ///   keeps full u64.
    ///
    /// # Errors
    ///
    /// `WireError::Json` on malformed JSON; `WireError::OutOfDomain` when
    /// a seq or clock counter exceeds `MAX_CROSS_RUNTIME_SEQ`.
    pub fn from_json_str(text: &str) -> Result<Self, WireError> {
        // Domain validation runs on the raw Value, where keys are STRINGS:
        // typed parsing collapses clock-key UUID aliases (HashMap<Uuid, _>
        // last-wins) and the typed Vec shares the observation-key collapse
        // hazard — the TS port validates every record pre-collapse and
        // throws RangeError on the same bytes (rounds 4 and 6). Value
        // objects preserve distinct string keys, so every counter is seen.
        //
        // Two hazards of the Value itself are handled here:
        // - Value's default object is BTreeMap (SORTED): typed parsing
        //   must use the ORIGINAL TEXT to preserve input-order last-wins
        //   (round 7 P1).
        // - serde's derived Deserialize also accepts POSITIONAL struct
        //   forms, which the object-field inspection below can't see:
        //   the wire schema is map-shaped, so positional forms are
        //   rejected outright (round 7 P2).
        let value: serde_json::Value = serde_json::from_str(text).map_err(WireError::Json)?;
        let observations_value = value.as_array().ok_or_else(|| {
            WireError::Json(serde::de::Error::custom("wire root must be an array"))
        })?;
        for observation in observations_value {
            let observation = observation.as_object().ok_or_else(|| {
                WireError::Json(serde::de::Error::custom(
                    "wire observations must be map-shaped (positional forms are not wire)",
                ))
            })?;
            if observation
                .get("seq")
                .and_then(serde_json::Value::as_u64)
                .is_some_and(|seq| seq > MAX_CROSS_RUNTIME_SEQ)
            {
                return Err(WireError::OutOfDomain);
            }
            if let Some(clock) = observation.get("clock") {
                let clock = clock.as_object().ok_or_else(|| {
                    WireError::Json(serde::de::Error::custom("wire clock must be map-shaped"))
                })?;
                if let Some(clocks) = clock.get("clocks") {
                    let clocks = clocks.as_object().ok_or_else(|| {
                        WireError::Json(serde::de::Error::custom(
                            "wire clock.clocks must be map-shaped",
                        ))
                    })?;
                    for counter in clocks.values() {
                        if counter.as_u64().is_some_and(|c| c > MAX_CROSS_RUNTIME_SEQ) {
                            return Err(WireError::OutOfDomain);
                        }
                    }
                }
            }
            // Payload variant bodies: Vector/Rotor must be map-shaped
            // (serde would also accept positional forms; TS rejects them,
            // and pre-fix TS smuggled NaN into projections — round 8).
            // Scalar's body is a bare f64 by design.
            if let Some(payload) = observation.get("payload").and_then(|p| p.as_object()) {
                for variant in ["Vector", "Rotor"] {
                    if let Some(body) = payload.get(variant) {
                        if !body.is_object() {
                            return Err(WireError::Json(serde::de::Error::custom(
                                "wire payload bodies must be map-shaped",
                            )));
                        }
                    }
                }
            }
        }
        // Typed parse from the ORIGINAL TEXT (preserves input-order
        // last-wins), then the last-wins duplicate collapse, mirroring
        // BTreeMap::insert (and the TS fromWire's per-record insert) —
        // validation saw every record.
        let observations: Vec<Observation> = serde_json::from_str(text).map_err(WireError::Json)?;
        let mut set = Self::new();
        for observation in observations {
            set.observations.insert(observation.key(), observation);
        }
        Ok(set)
    }

    /// Insert an observation. Returns `false` if the key already exists
    /// (insertion is idempotent — a re-delivered observation merges as a
    /// no-op).
    pub fn insert(&mut self, observation: Observation) -> bool {
        self.observations
            .insert(observation.key(), observation)
            .is_none()
    }

    /// Union-merge: absorb every observation whose key is absent.
    /// Returns `true` if anything changed.
    ///
    /// This is the entire CRDT. Union is a true join-semilattice — unlike
    /// the old geometric merge, nothing here can annihilate, reorder, or
    /// diverge.
    pub fn merge(&mut self, other: &Self) -> bool {
        let before = self.observations.len();
        for (key, observation) in &other.observations {
            self.observations
                .entry(*key)
                .or_insert_with(|| observation.clone());
        }
        self.observations.len() != before
    }

    /// Number of observations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.observations.len()
    }

    /// Whether the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.observations.is_empty()
    }

    /// Whether the key is present.
    #[must_use]
    pub fn contains(&self, key: &ObservationKey) -> bool {
        self.observations.contains_key(key)
    }

    /// Iterate in canonical key order — the deterministic iteration the
    /// projections rely on.
    pub fn iter(&self) -> impl Iterator<Item = &Observation> {
        self.observations.values()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]
    // Exactly-representable constants: bit equality is the point.

    use super::*;

    #[test]
    fn insert_is_idempotent_per_key() {
        let id = Uuid::new_v4();
        let mut set = ObservationSet::new();
        assert!(set.insert(Observation::new_scalar(id, 0, 1.0)));
        assert!(!set.insert(Observation::new_scalar(id, 0, 2.0)));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn merge_unions_disjoint_and_duplicate_keys() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut left = ObservationSet::new();
        left.insert(Observation::new_scalar(a, 0, 1.0));
        let mut right = ObservationSet::new();
        right.insert(Observation::new_scalar(b, 0, 2.0));
        right.insert(Observation::new_scalar(a, 0, 1.0)); // duplicate key

        assert!(left.merge(&right));
        assert_eq!(left.len(), 2);
        assert!(!left.merge(&right)); // idempotent
    }

    #[test]
    fn iteration_is_canonical_key_order() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let (first, second) = if a < b { (a, b) } else { (b, a) };
        let mut set = ObservationSet::new();
        set.insert(Observation::new_scalar(second, 1, 1.0));
        set.insert(Observation::new_scalar(first, 9, 2.0)); // low uuid, high seq
        set.insert(Observation::new_scalar(first, 0, 3.0));
        let keys: Vec<ObservationKey> = set.iter().map(Observation::key).collect();
        assert_eq!(keys, vec![(first, 0), (first, 9), (second, 1)]);
    }

    // A malformed observation — a non-finite component, or an axis whose
    // length overflows — has no rotor. The conversion says so (`None`)
    // instead of fabricating the identity.
    #[test]
    fn non_finite_rotor_observation_has_no_rotor() {
        let overflowing_axis = RotorObservation {
            w: 0.0,
            x: f64::MAX,
            y: f64::MAX,
            z: 0.0,
        };
        assert!(overflowing_axis.to_amari_rotor().is_none());
        let nan = RotorObservation {
            w: f64::NAN,
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        assert!(nan.to_amari_rotor().is_none());
        let zero_axis = RotorObservation {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert!(zero_axis.to_amari_rotor().is_none());
        assert!(RotorObservation::identity().to_amari_rotor().is_some());
        let quarter_turn_x = RotorObservation {
            w: std::f64::consts::FRAC_1_SQRT_2,
            x: std::f64::consts::FRAC_1_SQRT_2,
            y: 0.0,
            z: 0.0,
        };
        assert!(quarter_turn_x.to_amari_rotor().is_some());
    }

    // Finite components do not make a quaternion normalizable: the
    // predicate that every normalizing consumer skips on is "norm below the
    // floor OR not finite".
    #[test]
    fn is_degenerate_covers_the_floor_and_non_finite_norms() {
        let q = |w: f64, x: f64, y: f64, z: f64| RotorObservation { w, x, y, z };
        assert!(q(0.0, 0.0, 0.0, 0.0).is_degenerate());
        assert!(q(1e-13, 0.0, 0.0, 0.0).is_degenerate());
        assert!(
            q(0.0, f64::MAX, f64::MAX, 0.0).is_degenerate(),
            "norm overflows"
        );
        assert!(q(f64::NAN, 0.0, 0.0, 1.0).is_degenerate());
        assert!(q(f64::INFINITY, 0.0, 0.0, 0.0).is_degenerate());
        assert!(!q(1.0, 0.0, 0.0, 0.0).is_degenerate());
        assert!(!q(0.0, 1e-11, 0.0, 0.0).is_degenerate());
        assert!(!q(
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            0.0
        )
        .is_degenerate());
    }

    #[test]
    fn identity_rotor_observation_converts_to_identity_rotor() {
        let rotor = RotorObservation::identity()
            .to_amari_rotor()
            .expect("the identity observation converts");
        let m = rotor
            .to_rotation_matrix()
            .expect("identity rotor has a rotation matrix");
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for i in 0..3 {
            for j in 0..3 {
                assert!((m[i][j] - identity[i][j]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn serde_roundtrips_the_set() {
        let a = Uuid::new_v4();
        let mut set = ObservationSet::new();
        set.insert(Observation::new_scalar(a, 0, 1.5));
        set.insert(Observation::new_rotor(
            a,
            1,
            RotorObservation {
                w: 0.5,
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
        ));
        let json = serde_json::to_string(&set).expect("serialize");
        let back: ObservationSet = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(set, back);
    }
}
