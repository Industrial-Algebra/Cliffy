# Technical Backlog

Work items organized by target release. See [ROADMAP.md](./ROADMAP.md) for full context on each milestone.

---

## v0.4.0 — Salvage Phase 1 (DONE — #312 + cutover) + Typed Algebra

### Salvage Phase 1 — the sound floor ✅ (2026-08-27)

- [x] `ObservationSet` G-Set CRDT — merge = union; participant-scoped keys
- [x] Markley rotor consensus projection (deterministic Jacobi eigensolve)
- [x] Componentwise scalar/vector means (the boring floor)
- [x] Value-oracle probe suite — the February question answered by tests
- [x] Property tests for the set laws (commutative, associative, idempotent)
- [x] Deprecated machinery deleted (GeometricCRDT, GA3Lattice, consensus module)
- [x] WASM cutover: ObservationSet bindings; examples migrated
- [x] npm org migration: @industrialalgebra/cliffy-core + cliffy-tsukoshi
      (@cliffy-ga retired for 0.4.0+; Schubert pattern)

### cliffy-core: Typed Rotor API

- [ ] Replace raw GA3 rotation with `Rotor<3,0,0>` — `GeometricState` rotation via `Rotor::apply()` instead of manual sandwich
- [ ] Replace raw GA3 vectors with `Vector<3,0,0>` — position/displacement with `Vector::normalize()` and `Vector::norm()`
- [ ] `GeometricState.blend()` via `Rotor::slerp()` for correct manifold interpolation
- [ ] Transform composition via `Rotor::compose()`
- [ ] Rotor construction via `Rotor::from_vectors()` where applicable

### cliffy-protocols: Type-Safe Distributed State

- [ ] Type CRDT operations with Rotor/Vector/Bivector
  - `GeometricOp::Sandwich` → takes `Rotor<3,0,0>`, uses `Rotor::apply()`
  - `GeometricOp::Exponential` → takes `Bivector<3,0,0>`, uses `exp()` then `Rotor::apply()`
  - Operation composition via `Rotor::compose()`
- [ ] Type delta encodings
  - `DeltaEncoding::Additive` wraps `Vector<3,0,0>` (displacement)
  - `DeltaEncoding::Multiplicative` wraps `Rotor<3,0,0>` (transformation)
  - `DeltaEncoding::Compressed` wraps `Bivector<3,0,0>` (log-space)
  - Use `Rotor::logarithm()` and `Multivector::exp()` for compressed encoding
- [ ] Use `Rotor::slerp()` for consensus — iterative slerp for Fréchet mean, `Rotor::power(weight)` for weighted proposals
- [ ] `norm_squared()` for magnitude comparisons — replace `magnitude()` in lattice comparisons, use `grade_magnitude()` for grade-aware operations
- [ ] Storage integrity with `VerifiedMultivector` — validate multivectors on snapshot load (requires amari-core `phantom-types` feature)

### cliffy-test: SMT Backend + Statistical Bounds

- [ ] Bump amari-flynn 0.17.0 → 0.19.0 (check rand 0.8 compatibility)
- [ ] Add SMT proof export to invariants
  - `ImpossibleInvariant::export_smt()` → `precondition_obligation(name, desc, 1.0)`
  - `RareInvariant::export_smt()` → `hoeffding_obligation(name, samples, epsilon, delta)`
  - Both return `SmtProofObligation` for `.smt2` files
  - Add `verify_with_smt()` for Monte Carlo vs SMT cross-verification
- [ ] Enrich `InvariantTestReport` with statistical bounds
  - `confidence_interval: Option<(f64, f64)>` field
  - Use `MonteCarloVerifier::estimate_probability()` → (estimate, lower, upper)
  - Use `hoeffding_bound(n, epsilon)` for required sample count
  - Use `confidence_interval(successes, total, confidence)` for CI

---

## v0.5.0 — Production Polish

- [ ] **Near-identity precision loss in angle recovery — `cliffy_core::Rotor::{angle, slerp}` and everything downstream.** Diagnosis corrected by #366's round-2 review (R2.14) and replayed at its HEAD: `Rotor::xy(1e-8)` keeps `e12 = -5e-9` exactly, but its scalar part rounds to `1.0`, and `angle()` recovers the angle from the scalar alone — `2·acos(scalar)` — so it returns **0**. Nothing is refused: amari 0.25's `from_bivector` returns `Ok` for angle 0 (`e12 = 0`) and for angle `1e-8` (`e12 = -5e-9`) alike; an earlier version of this entry blamed a refusal and an identity fallback that do not happen. `slerp(1.0)` rebuilds from that angle and loses the rotation (`e12 = 0.0` where self has `-5e-9`); at `1e-7` rad the recovered angle is `9.884e-8` (1.2 % off), at `1e-6` rad `4.4e-5` off. The typed path (`to_amari_rotor`) maps `e1` to `y = 0.0` where `sin θ = 1e-8`. The wasm API exposes `angle` and `slerp`. Identical on `develop`. **Scope:** the loss is in angle *extraction* and *interpolation*, not in the constructors — changing constructors after the angle is lost cannot repair it. The repair is the one #366 applied to `RotorObservation::to_amari_rotor` (R2.10): recover the angle as `2·atan2(‖B‖, scalar)`, well conditioned at every angle; `slerp` inherits it. It moves bits for ordinary inputs, so it needs a RED test on `angle()`, `slerp(1.0)` and `apply(e1)` at `1e-8`, `1e-7`, `1e-6`, and a differential run. Belongs with the typed-algebra work, not with the Thue adoption.
- [x] **tsukoshi mirror of the rotor normalization** — done in #366 (round 2, R2.6): `rotorAsUnit`, `isDegenerateRotor`, `ROTOR_NORMALIZATION_FLOOR` in `protocols/observation.ts`, used by `rotorConsensus`; the shared vector `rotor_scale_invariant` pins both runtimes bit for bit.
- [ ] **tsukoshi mirror of the delta repair.** In Rust (#366, rounds 1–2) `StateDelta::between` selects by reconstruction fidelity or refuses the pair, `apply_delta` returns `Result` and never mutates on failure, and the store refuses before recording. `cliffy-tsukoshi/src/protocols/delta.ts` has constructors and an infallible `applyDelta`, which `storage.ts` applies unchecked: a hand-built compressed delta whose factor underflows still rescales the state to `0`. Same predicates, same tests (the `direct/…` cases), plus a shared vector.
- [ ] **`cliffy-alive` interaction thresholds are compatibility policy, not physics.** `MIN_SEPARATION = 1e-14` (#366, decision D2) reproduces the old prune's threshold: the spring force jumps from `0` to full strength across `next_up(1e-14)`, and a pair at the zone's edge gets no local force and no collision resolution. Kept for this migration by the round-2 review's answer to Q2; a redesign should relate a smooth ramp to cell scale and timestep.
- [ ] **Force direction policy in `cliffy-alive`.** Since #366 a `Force` whose direction vector is tiny — down to the smallest subnormal — has a full unit direction instead of being annihilated. Right for an intentional direction; an accidental residue can now visibly kick a cell (#366 round 2, claim C4). Decide whether a direction below a stated magnitude is "no direction".
- [ ] **Replay errors carry no operation context.** `DeltaApplyError` says that a replay failed and how, not which operation failed (#366 round 2, claim C6). Carry the operation's index or clock in the error, or wrap the replay in a tracing span.
- [ ] **Cargo manifest warnings.** `cargo` prints 14 manifest warnings on stable: `cliffy-alive` does not inherit `[workspace.lints]`, and `cliffy-protocols` / `cliffy-test` carry unused dependencies (`tokio`, `quickcheck_macros`). Not rustc or clippy diagnostics, so no gate fails — but they are in every CI log.
- [ ] **Scalar and vector means accept poison and overflow** (#366 round 2, R2.19). `scalar_mean` / `vector_mean` (`cliffy-protocols/src/projection.rs`; wasm ingress `protocols.rs`) sum raw payloads: two `MAX` samples give `Some(inf)` rather than `MAX`, and a NaN payload gives `Some(NaN)`, which serializes as JSON `null`. Pre-existing and outside the rotor work. Needs finite ingress, range-safe averaging, and cross-runtime fixtures. The rotor guard does not extend to these; do not assume it does.
- [ ] **The weighted eigen-mean is not invariant to uniform weight scaling** (#366 round 2, R2.20). One usable rotor `(0.6, 0.8, 0, 0)` with weight 1 comes back as itself; with weight `1e-25` as `(0, 1, 0, 0)`; with weight 0 as the identity. A positive rescale cannot change the dominant direction — the absolute Jacobi tolerance (`eigen.rs`, matrix accumulation in `projection.rs`) bypasses the solve. Needs a defined weight domain, an explicit zero-total policy, and a scale-independent solve, in both runtimes.
- [ ] **`RareInvariant::verify_with_smt` is a misnomer.** No SMT solver runs (#366: round 1 F6, round 2 R2.15). Preferred: a statistical name (`verify_bound`) with the historical name as a compatibility alias. API coherence work.
- [x] **`#[deprecated]` on `GeometricState::magnitude` carries `since = "TBD"`.** Done in #366 (round 3, R3.17): `TBD` passes both clippy lanes of this workspace, so the two item-local allows are gone. The round-2 entry here said it failed `deprecated_semver` — a claim that was never run. Replace `TBD` with the number in the release PR that decides it.
- [ ] **Component-wise rotor construction — upstream ask (amari).** amari 0.25 has no public constructor from scalar + bivector components; every path is the exponential of a bivector followed by a private normalization. A unit quaternion converted to a `Rotor` therefore reproduces it only to within `RotorObservation::TYPED_ROTOR_TOLERANCE` (16 ε; measured, as rotations, worst 2.34 ε over 67,905 observations — round 4 — five ulps for `(1, 2, 3, 1)`) — a `cos(π/2)` = `6.1e-17` scalar for an exact half-turn, `±0.0` signs — which #366 states and tests rather than hides (round 3, R3.7: it used to say "one ulp"). An exact constructor removes the gap.
- [ ] **tsukoshi's `MemoryStore` shares none of the Rust store's semantics.** (#366 rounds 3 and 4; found by probe while fixing R3.3, confirmed by the round-4 review as C11.) `cliffy-tsukoshi/src/protocols/storage.ts` still caches a `currentState` that compaction bakes in (the Rust R2.5 defect), replays only operations strictly after the snapshot's clock — a concurrent operation is never recovered (R3.3) — and `appendOperation` returns `void`: no arithmetic, causal or duplicate validation (R3.4, R3.11), no one-tick rule, no by-value clock comparison, no prefix rule for snapshots (R4.1–R4.4), and none of round 5's: a snapshot is not verified against the log, a latest snapshot can be pruned away, the seed stamps with `Date.now`. Port the Rust contract with vitest, as its own change; the round-4 review's answer to Q7 is that it may follow the Rust blockers, provided no claim of equivalent store semantics is made until it does.
- [ ] **No aggregate delta.** (#366 round 4, R4.2.) The store requires every operation to be one tick of its source (`DeltaApplyError::NotOneTick` otherwise); a delta spanning several of a node's operations cannot be recorded and would hide an unseen one as a duplicate if it could. If a protocol needs to ship several operations as one message, that is a batch of one-tick deltas, not a multi-tick `StateDelta`.
- [ ] **The fidelity bound is on the rounded deviation.** (#366 round 4, R4.10.) `StateDelta::between` compares `|to − reconstruction|` exactly against the exact `tolerance × scale`, but that deviation is itself a rounded subtraction, so the actual coefficient error can exceed the bound by up to half an ulp of the deviation — `9.999999999999992e-31` on a bound of `1e-10` for `(1e20, −1e-10) → (1, 1e-10)`, pinned — and at most half an ulp of the bound, `2^-87` there, `6.5e-17` of it (the round-5 text said `1e-20` was the most; it is what the example shows). Stated; immaterial at the tolerance's purpose. A bound on the actual coefficients would carry the subtraction's residual (an error-free transformation) into the comparison.
- [ ] **Rare-invariant estimates are unconditional over attempts, skips included.** (#366 round 3, R3.20.) A check that returns `Skipped` is a non-failure, so 185 skips verify a bound of `0.1`. Stated on `verify_with_smt`, with the cost named. An estimate conditional on the skip's precondition — eligible draws counted separately, zero eligible inconclusive — would be a different estimator.
- [ ] **The store refuses where it could wait.** (#366 round 3, D4.) An operation whose prerequisite is not yet in the log is refused with `MissingPrerequisite`, not held: the caller re-submits it when the predecessor arrives. A pending queue is a protocol-layer feature unless a consumer needs it.
- [ ] **`verify_invariant!` has no inconclusive outcome.** (#366 round 5, R5.18.) The macro asserts that no sample violated the invariant — the report's raw failures — and so passes where a rare invariant's report says `verified: false` (`Inconclusive`): one clean sample violates nothing and confirms nothing. Its doc says so since round 5; the JavaScript `testRare` decides by the estimator like the Rust report. An explicit inconclusive outcome for assertion callers would change the macro's behaviour.
- [ ] **`Instant::now` on `wasm32-unknown-unknown`.** (#366 round 5, R5.4, what it did not cover.) The store's wall clock is configured (`MemoryStoreConfig::now_ms`) and the store is tested in a browser. Still calling the standard clock, which panics on that target: `cliffy_core::Event::new` (`event.rs`, `Instant::now`), `cliffy_protocols::sync` (`sync.rs`: `Instant::now` twice and `SystemTime::now` once), and `cliffy_test::EmergentRegistry::record` (`invariants.rs`, `Instant::now`). None is reached by the wasm crate's own `Event`, its store or its test surface — its `Event` is a separate implementation — and none is exercised in the wasm lane.
- [ ] **Callers of `GeometricStore` outside this workspace are not audited.** (#366 rounds 4–5, D4 and D6.) `MemoryStore` is the only implementor in the tree; whether a downstream caller appends without a causal basis, replaces a base with `save_snapshot`, or builds `MemoryStoreConfig` without `..`, is unknown. Every one of those is a compile error or a runtime refusal now.
- [ ] Implement `initHtml()` integration / export `DOMProjection` from cliffy-wasm
- [ ] Add TypeScript type definitions for `html.ts` (eliminate `any` casts)
- [ ] Add cleanup for orphaned subscriptions (WeakRef-based disposal pattern)
- [ ] Remove `any` types from PureScript Foreign.js (JSDoc types or convert to TS)
- [ ] Performance profiling of hot paths (subscription propagation, geometric operations)
- [ ] Audit race conditions in subscription graph

---

## v0.6.0 — API Coherence

- [ ] Unify TypeScript/PureScript API naming (document intentional differences, fix unintentional ones)
- [ ] PureScript bindings: decide maintain vs archive
- [ ] Expand Playwright E2E tests (per-example tests, cross-browser, performance regression)
- [ ] Example audit — verify all advertised features work (design-tool completeness, etc.)
- [ ] Update `examples/vite.config.shared.ts` for all template types
- [ ] Document editor enhancements:
  - [ ] Wire up Force Sync button with visible CRDT merge
  - [ ] Add remote user cursor position updates
  - [ ] Show CRDT operation history visualization
- [ ] Rewritten documentation (getting-started, API reference, architecture guide)
- [ ] Add example CI workflow (build all examples, run example-specific tests)
- [ ] Remove `archive/` — migrate `archive/cliffy-alive` into new cliffy-alive crate as reference, delete the rest
- [ ] Deprecate and remove dead code paths

---

## Deferred / 2.0

- [ ] Higher-dimensional algebras: PGA Cl(3,0,1) and CGA Cl(4,1,0)
- [ ] Schubert calculus conflict resolution (Grassmannian intersections, enumerative merge)
- [ ] AI-composable DSL design
- [ ] cliffy-alive: Replace custom CA with amari-automata `GeometricCA`
  - `InverseDesigner` for target layout → rule discovery
  - `SelfAssembler` / `UIAssembler` for self-assembling UI
  - `CayleyNavigator` for algebraic structure exploration

---

## Completed

<details>
<summary>Completed items (click to expand)</summary>

### Export/Packaging
- [x] Export `html.ts` from `cliffy-wasm` package — post-build script copies to pkg/, import via `cliffy-wasm/html`
- [x] Create main `Cliffy.purs` module — FRP primitive re-exports
- [x] Wire up PureScript package dependencies — git dependency in `packages.dhall.template`

### Documentation
- [x] Document Behavior.map() vs Array.map() distinction
- [x] Create Algebraic TSX migration guide (docs/migration-guide.md)
- [x] Update CLAUDE.md code examples with Algebraic TSX
- [x] Update getting-started.md with Algebraic TSX
- [x] Create API reference with rendering examples
- [x] Add Algebraic TSX section to ROADMAP.md
- [x] Audit existing examples for Algebraic TSX
- [x] Update README.md quick start with `npx create-cliffy`
- [x] Create cliffy-purescript README
- [x] Document PureScript FFI patterns (docs/purescript-ffi-patterns.md)

### Examples
- [x] Collaborative Whiteboard — real-time drawing with geometric transforms
- [x] Multiplayer Game — high-frequency state sync, interpolation
- [x] Shared Document Editor — CRDT text, presence indicators
- [x] Design Tool — complex geometric operations, undo/redo
- [x] tsx-counter — basic `html` tagged template usage
- [x] tsx-todo — list rendering, component composition
- [x] tsx-forms — form validation, GA-inspired API
- [x] purescript-counter — Cliffy.Html DSL
- [x] purescript-todo — ADTs for state, list rendering
- [x] testing-showcase — cliffy-test geometric invariants
- [x] geometric-transforms — rotor rotations, composition, slerp
- [x] crdt-playground — geometric CRDT operations
- [x] p2p-sync — WebRTC state synchronization
- [x] gpu-benchmark — WebGPU/WASM performance testing

</details>

---

## References

- [ROADMAP.md](./ROADMAP.md) — Full development roadmap
- [CLAUDE.md](./CLAUDE.md) — Development standards and architecture
