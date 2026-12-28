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
    /// parity fixtures pin this formula on ordinary inputs; what consumers
    /// normalize by is [`Self::as_unit`], which does not share those limits.
    #[must_use]
    pub fn norm(&self) -> f64 {
        self.dot(self).sqrt()
    }

    /// An observation whose computed norm is below this carries no
    /// rotation a consumer should use. The consensus contract's
    /// "degenerate" floor — on the norm as binary64 computes it, so an
    /// observation whose true norm is just under it is accepted when the
    /// rounded norm is not: `(9.999999999999998e-13, 1.66e-20, 0, 0)`
    /// (review round 3, R3.19).
    pub const NORMALIZATION_FLOOR: f64 = 1e-12;

    /// How far apart two unit quaternions are **as rotations**: the
    /// smaller, over `other` and `-other`, of the largest coefficient-wise
    /// distance from `self` — a quaternion and its negative are the same
    /// rotation. The smaller of the two by its own value, not the
    /// representative a positive dot product favours: that one is the
    /// nearest in the Euclidean norm, which is not always the nearest
    /// coefficient by coefficient (review round 5, R5.5: `min` was chosen
    /// by the dot product). This is the measure
    /// [`Self::TYPED_ROTOR_TOLERANCE`] is stated in, and the only one
    /// under which a bound on [`Self::to_amari_rotor`] can hold: near the
    /// hemisphere boundary the consensus rounds a tiny scalar to zero and
    /// its hemisphere rule picks the other representative, so the same
    /// rotation comes back with every sign flipped (review round 4, R4.5:
    /// `(1e-16, -1, 0, 0)` measured `2.0` — `9e15` ε — as representatives).
    #[must_use]
    pub fn rotation_distance(self, other: Self) -> f64 {
        let farthest = |sign: f64| {
            [
                self.w - sign * other.w,
                self.x - sign * other.x,
                self.y - sign * other.y,
                self.z - sign * other.z,
            ]
            .iter()
            .fold(0.0, |farthest: f64, &d| farthest.max(d.abs()))
        };
        farthest(1.0).min(farthest(-1.0))
    }

    /// How far, as rotations ([`Self::rotation_distance`]),
    /// [`Self::to_amari_rotor`]'s image may sit from the unit quaternion
    /// the consensus returns.
    ///
    /// An empirical bound, not a proof from counting operations. Measured
    /// by [`rotation_distance`](Self::rotation_distance) as it is — the
    /// smaller of the two representatives' distances, review round 5,
    /// R5.5; the round-4 distance chose by the dot product, and gave the
    /// same four numbers on these sweeps: `2.34` ε over the 67,905
    /// observations the sweep in `projection.rs` compares — 200 random
    /// ones drawn at each magnitude `2^k`, `k = -300..=300`, each
    /// coefficient uniform in `[-0.5, 0.5) · 2^k`, those degenerate under
    /// the floor skipped; `2.56` ε over 1,154,377 with seventeen times the
    /// draws; `2.50` ε over 1,159,206 and `2.63` ε over 1,155,336 with the
    /// interval shifted to `[0.25, 1.25)` and to `[-0.75, 0.25)`. All four
    /// are one command in the tree: `cargo test -p cliffy-protocols --lib
    /// typed_rotor_sweep_measurements -- --ignored --nocapture`, with `--release`
    /// for eighty seconds against ten minutes. Between
    /// *representatives* there is no bound: at the hemisphere boundary the
    /// same rotation comes back with every sign flipped — `2.0` absolute
    /// for `(1e-16, -1, 0, 0)`, `0.28` ε as a rotation. Not tightened to
    /// the measurement. There is no component-wise rotor constructor in
    /// amari 0.25 to do better with.
    pub const TYPED_ROTOR_TOLERANCE: f64 = 16.0 * f64::EPSILON;

    /// The representative the consensus returns, and the one
    /// [`Self::to_amari_rotor`] converts from: a non-negative scalar, and
    /// on a zero scalar a non-negative axis sum. A quaternion and its
    /// negative are the same rotation; a comparison of two rotations is
    /// [`Self::rotation_distance`], not of their representatives.
    #[must_use]
    pub fn canonical(self) -> Self {
        if self.w < 0.0 || (self.w == 0.0 && self.x + self.y + self.z < 0.0) {
            Self {
                w: -self.w,
                x: -self.x,
                y: -self.y,
                z: -self.z,
            }
        } else {
            self
        }
    }

    /// This observation as a unit quaternion, or `None` when it carries no
    /// rotation: the zero element, any non-finite component, or a computed
    /// norm below [`Self::NORMALIZATION_FLOOR`].
    ///
    /// A rotor observation is a quaternion *up to scale* — that is the
    /// consensus's contract, and it normalizes — so a finite, nonzero
    /// observation is a rotation whatever its magnitude. `(0, MAX, MAX, 0)`
    /// is a 180° turn about `(1, 1, 0)`; the naive [`Self::norm`] overflows
    /// to `inf` for it, and dividing by that produced four zeros, and then
    /// the identity rotor. So: the ordinary path is kept bit-for-bit (the
    /// parity fixtures pin it), and a norm that over- or underflows is
    /// settled by the largest component instead. Every consumer that
    /// normalizes a rotor observation goes through here — the consensus,
    /// the result normalization, the conversion, the wire ingress, and the
    /// tsukoshi mirror.
    #[must_use]
    pub fn as_unit(&self) -> Option<Self> {
        if ![self.w, self.x, self.y, self.z]
            .iter()
            .all(|c| c.is_finite())
        {
            return None;
        }
        let norm = self.norm();
        if norm.is_finite() && norm >= Self::NORMALIZATION_FLOOR {
            return Some(self.scaled_by(norm));
        }
        // The naive norm is `0` (underflow) or `inf` (overflow). The largest
        // component is a lower bound on the true norm: below the floor, the
        // observation is degenerate; at or above it, rescale by it first —
        // the scaled quaternion has components in `[-1, 1]`, one of them
        // `±1`, and a norm in `[1, 2]` that neither over- nor underflows.
        let largest = [self.w, self.x, self.y, self.z]
            .iter()
            .fold(0.0_f64, |m: f64, &c| m.max(c.abs()));
        if largest < Self::NORMALIZATION_FLOOR {
            return None;
        }
        let scaled = self.scaled_by(largest);
        Some(scaled.scaled_by(scaled.norm()))
    }

    /// Whether this observation carries no rotation — the complement of
    /// [`Self::as_unit`]. The consensus, the result normalization and the
    /// wire ingress skip on it: "degenerate: skip, never fabricate".
    #[must_use]
    pub fn is_degenerate(&self) -> bool {
        self.as_unit().is_none()
    }

    fn scaled_by(&self, divisor: f64) -> Self {
        Self {
            w: self.w / divisor,
            x: self.x / divisor,
            y: self.y / divisor,
            z: self.z / divisor,
        }
    }

    fn axis_norm(&self) -> f64 {
        self.x.hypot(self.y).hypot(self.z)
    }

    /// Convert to an amari `Rotor<3,0,0>` for applying rotations.
    ///
    /// Goes through axis–angle and amari's own `from_axis_angle`, so the
    /// result differs from the unit quaternion by a few ulps — bounded, as
    /// a rotation, by [`Self::TYPED_ROTOR_TOLERANCE`] — a deterministic
    /// function of the input, which is all the projection contract requires. The half-angle
    /// comes from `atan2(‖axis‖, w)`, which is accurate at every angle;
    /// `acos(w)` loses half its digits near the identity.
    ///
    /// `None` exactly when [`Self::as_unit`] is `None` — the same
    /// observation the consensus would skip. Everything else is a rotation:
    /// a scaled identity is the identity, a `(0, MAX, MAX, 0)` is a 180°
    /// turn, and `(1, 5e-13, 0, 0)` is a rotation of `1e-12` radians about
    /// `e1` — an axis is present or absent, never "too small" (review round
    /// 3, R3.6: an axis shorter than `1e-12` was replaced by the identity).
    /// The observation is converted from its [`Self::canonical`] form — for
    /// a negative-scalar observation that is the other representative than
    /// on `develop`, the same rotation. The conversion never fabricates a
    /// rotor.
    ///
    /// # Not bit-identical to the consensus — and not canonical
    ///
    /// amari 0.25 has no component-wise rotor constructor — every public
    /// one goes through the exponential of a bivector — so the typed rotor
    /// is the trigonometric image of the observation's angle and axis. It
    /// is the same rotation as the consensus's unit quaternion, to within
    /// [`Self::TYPED_ROTOR_TOLERANCE`] measured by
    /// [`Self::rotation_distance`], and no better: five ulps for `(1, 2,
    /// 3, 1)`; the scalar part of an exact half-turn is `cos(π/2)`, where
    /// the consensus has `0.0`; and the signs of zero components may differ
    /// (`-0.0` against `0.0`). The result's own sign is whatever the
    /// trigonometry gives and is **not** promised canonical: 465 of the
    /// 1,000 half-turns with integer axes `1..=10` cubed come back with a
    /// negative scalar (review round 4, R4.8). The projection path never
    /// goes through this conversion.
    #[must_use]
    pub fn to_amari_rotor(&self) -> Option<Rotor<3, 0, 0>> {
        let unit = self.as_unit()?.canonical();
        let axis_norm = unit.axis_norm();
        if axis_norm == 0.0 {
            // No axis: the identity.
            return Some(Rotor::identity());
        }
        let half_angle = axis_norm.atan2(unit.w);
        let axis = amari_core::Vector::from_components(
            unit.x / axis_norm,
            unit.y / axis_norm,
            unit.z / axis_norm,
        );
        Rotor::from_axis_angle(&axis, 2.0 * half_angle).ok()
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

    // `None` exactly when `as_unit` is `None` — what the consensus skips.
    // Everything else is a rotation.
    #[test]
    fn non_finite_rotor_observation_has_no_rotor() {
        let q = |w: f64, x: f64, y: f64, z: f64| RotorObservation { w, x, y, z };
        assert!(q(f64::NAN, 0.0, 0.0, 1.0).to_amari_rotor().is_none());
        assert!(q(f64::INFINITY, 0.0, 0.0, 0.0).to_amari_rotor().is_none());
        assert!(q(0.0, 0.0, 0.0, 0.0).to_amari_rotor().is_none());
        assert!(q(0.0, 1e-200, 0.0, 0.0).to_amari_rotor().is_none());
        assert!(RotorObservation::identity().to_amari_rotor().is_some());
        let quarter_turn_x = q(
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            0.0,
        );
        assert!(quarter_turn_x.to_amari_rotor().is_some());
    }

    fn assert_close(actual: [f64; 4], expected: [f64; 4], what: &str) {
        for i in 0..4 {
            assert!(
                (actual[i] - expected[i]).abs()
                    <= 2.0 * f64::EPSILON * expected[i].abs().max(1e-300),
                "{what}: {actual:?} vs {expected:?}"
            );
        }
    }

    // The unit quaternion, robustly. Ordinary inputs take the parity-pinned
    // path bit-for-bit; what makes the naive norm overflow or underflow is
    // settled by the largest component.
    #[test]
    fn as_unit_is_the_ordinary_path_and_survives_the_norm_limits() {
        let q = |w: f64, x: f64, y: f64, z: f64| RotorObservation { w, x, y, z };
        let half = std::f64::consts::FRAC_1_SQRT_2;
        // Ordinary: `c / norm`, exactly as the consensus computed it.
        let ordinary = q(3.0, 4.0, 0.0, 0.0);
        let n = ordinary.norm();
        assert_eq!(
            ordinary.as_unit().map(|u| [u.w, u.x, u.y, u.z]),
            Some([3.0 / n, 4.0 / n, 0.0, 0.0])
        );
        // Overflow of the naive norm: a rotation, not garbage (to an ulp —
        // `1 / sqrt(2)` divides to one ulp below the constant).
        for large in [f64::MAX, 1e200, 1e160] {
            let unit = q(0.0, large, large, 0.0).as_unit().expect("a rotation");
            assert_close(
                [unit.w, unit.x, unit.y, unit.z],
                [0.0, half, half, 0.0],
                "large scale",
            );
        }
        // Underflow of the naive norm, true norm below the floor.
        let tiny = q(0.0, 1e-200, 0.0, 0.0);
        assert_eq!(tiny.norm(), 0.0);
        assert!(
            tiny.as_unit().is_none(),
            "true norm 1e-200 is below the floor"
        );
        let small = q(0.0, 1e-11, 0.0, 0.0).as_unit().expect("above the floor");
        assert_close(
            [small.w, small.x, small.y, small.z],
            [0.0, 1.0, 0.0, 0.0],
            "small scale",
        );
        // Degenerate: zero, non-finite, below the floor — and not the
        // large-scale observation, whose naive norm overflows.
        for bad in [
            q(0.0, 0.0, 0.0, 0.0),
            q(1e-13, 0.0, 0.0, 0.0),
            q(f64::NAN, 1.0, 0.0, 0.0),
            q(1.0, f64::INFINITY, 0.0, 0.0),
        ] {
            assert!(bad.is_degenerate(), "{bad:?}");
        }
        assert!(!q(0.0, f64::MAX, f64::MAX, 0.0).is_degenerate());
    }

    // A rotor observation is a quaternion up to scale: the consensus
    // normalizes, so a finite nonzero observation carries a rotation
    // whatever its magnitude. The naive norm overflows above ~1e154, and
    // round 2 first skipped those and then refused them; the reviewer's
    // C8(b) asked which was right. Neither: normalize robustly, and let
    // the conversion and the consensus agree on what the result is.
    #[test]
    fn large_scale_observations_are_rotations() {
        let q = |w: f64, x: f64, y: f64, z: f64| RotorObservation { w, x, y, z };
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let turn = q(0.0, f64::MAX, f64::MAX, 0.0).to_amari_rotor();
        assert!(
            turn.is_some(),
            "a 180-degree turn about (1, 1, 0), at any scale"
        );
        let mut set = ObservationSet::new();
        set.insert(Observation::new_rotor(
            Uuid::nil(),
            0,
            q(0.0, f64::MAX, f64::MAX, 0.0),
        ));
        let consensus = crate::projection::rotor_consensus(&set).expect("a rotation, not a skip");
        let d = consensus.dot(&q(0.0, half, half, 0.0));
        assert!((d - 1.0).abs() < 1e-12, "consensus {consensus:?}");

        // Consistency with the consensus, which normalizes: a scaled
        // identity is the identity, not "axis-less".
        assert!(q(0.5, 0.0, 0.0, 0.0).to_amari_rotor().is_some());
        assert!(q(2.0, 0.0, 0.0, 0.0).to_amari_rotor().is_some());
    }

    // A quaternion and its negative are the same rotation, so the distance
    // between two rotations is the smaller of the distances to either
    // representative: `min(maxᵢ |pᵢ − qᵢ|, maxᵢ |pᵢ + qᵢ|)`. It is not the
    // distance to the representative the dot product favours: that one is
    // the nearest in the Euclidean norm, which is not always the nearest
    // coefficient by coefficient. (Review round 5, R5.5: an orthogonal
    // pair measured `0.908` against one representative and `1.316` against
    // the other; two ordinary directions, `1.092` where `0.892` is right.
    // The sweep could not see it: it compares near-equal rotations.)
    #[test]
    fn rotation_distance_does_not_depend_on_the_representative() {
        let make = |w: f64, x: f64, y: f64, z: f64| RotorObservation { w, x, y, z };
        let opposite = |of: RotorObservation| make(-of.w, -of.x, -of.y, -of.z);

        let half = make(0.5, 0.5, 0.5, 0.5);
        let orthogonal = make(1.0, -0.5, -0.5, 0.0).as_unit().unwrap();
        assert_eq!(
            half.dot(&orthogonal),
            0.0,
            "the tie the dot product cannot break"
        );
        assert_eq!(half.rotation_distance(orthogonal), 0.908_248_290_463_863_1);
        assert_eq!(
            half.rotation_distance(opposite(orthogonal)),
            0.908_248_290_463_863_1
        );

        let long = make(12.0, 5.0, 0.0, 0.0).as_unit().unwrap();
        let mixed = make(1.0, -3.0, 5.0, 0.0).as_unit().unwrap();
        assert_eq!(long.dot(&mixed), -0.039_007_119_449_008_476);
        assert_eq!(long.rotation_distance(mixed), 0.891_707_937_452_494_5);
        assert_eq!(mixed.rotation_distance(long), 0.891_707_937_452_494_5);

        // Far apart as well as near: every sign, on either side, and
        // either order. And bounded: `|p − q|² + |p + q|² = 4` for unit
        // `p` and `q`, so the smaller Euclidean distance is at most
        // `√2`, and no coefficient distance exceeds it.
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut draw = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            f64::from_bits((state >> 12) | (0x3ff0_0000_0000_0000)) - 1.5
        };
        let signs = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
        let mut pairs = 0;
        while pairs < 2_000 {
            let (one, other) = (
                make(draw(), draw(), draw(), draw()).as_unit(),
                make(draw(), draw(), draw(), draw()).as_unit(),
            );
            let (Some(first), Some(second)) = (one, other) else {
                continue;
            };
            pairs += 1;
            let distance = first.rotation_distance(second);
            assert_eq!(
                second.rotation_distance(first),
                distance,
                "{first:?} {second:?}"
            );
            for (sign_first, sign_second) in signs {
                let (one, other) = (first.scaled_by(sign_first), second.scaled_by(sign_second));
                assert_eq!(one.rotation_distance(other), distance, "{one:?} {other:?}");
            }
            assert!(
                distance <= std::f64::consts::SQRT_2,
                "{first:?} {second:?}: {distance}"
            );
        }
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
