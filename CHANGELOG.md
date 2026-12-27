# Changelog

All notable changes to Cliffy are documented here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[SemVer](https://semver.org/).

## [Unreleased]

### Changed (WS-A — Amari 0.25.0-Thue adoption)

- `amari-core` 0.24.1 → **0.25.0**, `amari-flynn` 0.24.1 → **0.25.0**.
  Thue ships the full amari-core correctness remediation (CORE-W00..W04,
  the M-REP-D AVX2 kernel repair) — "mathematical correctness is
  paramount; compatibility is not a constraint" (Amari audit policy).
  Cliffy's adoption, by site:
  - `Multivector::magnitude()` → `coefficient_norm()` everywhere (the
    audit's vocabulary: the coefficient L2 norm is signature-independent
    and is NOT the signed metric quadratic form). **Not a pure rename in
    value:** 0.24.1's `magnitude` computed `sqrt(|⟨A rev(A)⟩₀|)` with
    operand pruning; 0.25.0's `coefficient_norm` is a scaled coefficient
    L2. On ordinary inputs they differ by up to one ulp in either direction
    (‖(1,2,3)‖: `3.7416573867739413` → `3.741657386773941`), and the rotor
    conversions shift bits accordingly. Measured at `e51cb3e` against
    `develop` with a differential harness: `Rotor::from_axis_angle` 0/36
    changed; `Rotor::to_amari_rotor` 7/36 and
    `RotorObservation::to_amari_rotor` 18/36 changed, every one by
    rounding (≤ 16 ulp of a coefficient, or a ~1e-16 coefficient near
    zero); `GeometricState::magnitude` 11/19 changed — 2 by rounding, 9
    where `develop` printed `0.0` for norms below `1e-14` (the prune) and
    the true norm is printed now. The parity *fixtures* stayed byte-stable
    because their inputs lie where both agree. `GeometricState::magnitude()` is a
    real `#[deprecated]` alias for one release cycle — **Rust only**: the
    wasm export keeps the JS name `magnitude()` and delegates to
    `coefficient_norm()`.
  - `Multivector::normalize()` removed upstream (CORE-07: it divided by the
    indefinite metric norm and pruned at 1e-14, scale-dependently). Each
    Cliffy site normalizes explicitly by coefficient norm, its policy
    stated, through one robust primitive —
    `cliffy_core::unit_coefficient_norm` (divide by the largest
    coefficient, then by the bounded norm). The one-step
    `mv * (1.0 / norm)` overflowed to NaN/inf for the smallest subnormals
    and collapsed `(MAX, MAX, 0)` to zero. Policies: `GeometricState::
    normalize` (`None` for the zero element and for non-finite input; no
    tolerance), `Rotor::normalize` (identity), `reflection` (the normal is
    rescaled before amari's typed `Vector::normalize`, whose naive metric
    square lost the unit normal at `2e-162`; a zero or non-finite normal
    falls back to the e1-plane — pre-existing, now tested), physics
    `unit_or_zero` (zero); the generators keep a local helper behind their
    own `> 0.1` guards.
  - **`cliffy-alive` behaviour changes, stated:** the connection spring has
    an explicit dead zone, `MIN_SEPARATION = 1e-14` — cells closer than
    that exert no spring force. It used to be a side effect of the
    algebra's prune; with the prune gone the same separation gave a
    full-strength spring between cells at each other's position. The
    velocity limit is now enforced for tiny velocities the prune used to
    skip (with `max_velocity = 5e-16`: `1e-14` used to be clamped to
    **zero** and `1e-15` left unclamped; both are `5e-16` now); a `Force`
    whose direction vector is tiny is no longer annihilated (`develop`
    gave a magnitude-1 force a zero direction); and colliding coincident
    cells separate along the unit direction of their displacement instead
    of staying stuck. The connection spring itself is bit-identical to
    `develop` on all 11 probe separations (`5e-324` … `2`).
  - Fallible rotor API: `Rotor::{from_bivector, from_axis_angle,
    to_rotation_matrix, apply_to_vector}` and `Multivector::exp()` return
    `Result`; test fixtures `.expect()`.
    `RotorObservation::to_amari_rotor` returns `Option` — `None` for a
    non-finite or non-normalizable observation rather than a fabricated
    identity rotor (used by tests and conversions only; the projection path
    works on plain quaternion components). `cliffy_core::Rotor::
    to_amari_rotor` guards a non-finite plane or angle explicitly and
    documents its identity fallback: `Rotor` accepts arbitrary `GA3`
    without validating rotor structure, so that fallback is a sanitize,
    not an excluded case.
  - **`delta.rs` repaired** (round-1 review, P1). The untagged
    `compute_delta_compressed` returned an additive difference tagged
    `Compressed` for near-zero states — so `0 → 2` stayed `0` — and
    overflowed for large ratios; the `exp` fallback this PR first added
    then *added a log-space payload to the state* (`1e-9 → exp(710)·1e-9`
    came back as `710.000000001`). Now `StateDelta::between` chooses the
    encoding while both states are in hand — the one that reconstructs the
    target more faithfully, additive winning ties; compressed is taken only
    where it beats additive, the cancellation cases (`1 → 1e-20`, whose
    additive delta is `-1.0`). `apply_delta` and `DeltaBatch::apply_to`
    return `Result` and never mutate on failure;
    `GeometricStore::append_operation` refuses an inapplicable delta before
    recording anything; `get_current_state` / `recover_state` report a
    failing replay instead of hiding it. `Compressed` has the **same
    payload size** as `Additive` and is kept for parity with tsukoshi's
    `DeltaEncoding`; that mirror carries the same defect and is a
    follow-up.
  - `amari-flynn`: `verify_probability_bound` → `verify_violation_bound`.
    What is preserved is the **frame** — the predicate is true on failure,
    the comparison direction is the same. The estimator is not: 0.25
    returns a different, tighter interval and can reach a different verdict
    on the same samples (1,000 clean samples at bound 0.05: 0.24.1
    `Inconclusive`, upper 0.0774; 0.25 `Verified`, upper 0.0429).
    `verify_with_monte_carlo` now REQUIRES the hold predicate (0.24.1
    hard-coded `|| true`, which made the cross-check vacuous). The
    cross-check samples the invariant's own check against its declared
    bound; it does **not** solve the exported SMT text, which encodes the
    bound, not the check. `RareInvariant::verify_with_smt` no longer
    routes through the Hoeffding obligation's Monte Carlo path, which
    ignores the predicate and called an always-failing invariant
    `Verified`. A zero sample count panics at Cliffy's boundary, documented
    (`verify(0)` used to return a vacuously verified report).
  - `Vector::mv` is private; test code uses `as_multivector()`.
- **Fixed (author-found during round-1 triage, same class as F7):** the
  rotor degeneracy guard was `norm < 1e-12`, which a non-finite norm falls
  through. `(0, MAX, MAX, 0)` has norm `inf`; `rotor_consensus` divided by
  it, got four zeros, and returned the **identity rotor** from an
  observation carrying no rotation; the wasm ingress `observeRotor` recorded
  the zero quaternion, and a NaN component would have poisoned the
  consensus. One predicate, `RotorObservation::is_degenerate` (below the
  floor **or not finite**), now gates the consensus, the result
  normalization and the ingress (which refuses with its own message).
  Ordinary inputs are bit-identical — the parity fixtures pin them.
  Pre-existing on `develop`; the tsukoshi mirror carries the same hole
  (BACKLOG).
- Adoption evidence: **346 nextest + 32 doctests green on the pinned
  nightly AND stable (1.101.0)** (was 313 before the round-1 fixes; +33
  tests, plus one wasm-gated binding test for the CI browser suite), clippy `-D warnings --all-targets --all-features` both lanes,
  parity fixtures **byte-stable** (`f61c743…` / `5f224136…`), rustdoc 0
  warnings. The fixtures cover the wire path only; the bit-level changes
  above were measured with a differential harness against `develop` and
  are expected consequences of the scaled L2, the pruning removal and the
  corrected exponential — documented here, not denied.
- Stable-lane lint repairs required by clippy 1.101.0 on code this change
  does not otherwise touch (behaviour-identical): `ui_organism.rs` index
  loops iterate the grid directly (`needless_range_loop`), the
  `propagation` bench moves its tick counter into the subscription
  (`redundant_clone`), and the `#[deprecated]` alias states `since`.

### Removed (breaking — Phase 2 WS0, the salvage reaches tsukoshi)

- `cliffy-tsukoshi`: `GeometricCRDT`, `GeometricOperation`, `OperationType`,
  `geometricMean` (protocols/crdt), `GeometricConsensus` + consensus
  plumbing (protocols/consensus), and `GA3Lattice` (magnitude-dominance
  join) — the pre-salvage surface the Rust cutover (#313) deleted but the
  TypeScript twin kept shipping (RABBIT_HOLE_2026-09-20: the salvage
  audited modules, not products). Failure modes are the same as the Rust
  deletions: replay-merge annihilation, `nextOpId++` cross-replica
  collisions, non-semilattice join.
- tsukoshi version diverges upward: **0.4.0 → 0.5.0** (breaking removal).
  The componentwise floor (`ComponentLattice`, `latticeJoin`,
  `latticeMeet`) remains — the salvage blessed it.

### Added

- `cliffy-tsukoshi`: **`ObservationSet`** (G-Set CRDT, merge = union) with
  `scalarObservation`/`vectorObservation`/`rotorObservation` constructors,
  canonical `(participant, seq)` iteration, and Rust-compatible JSON wire
  format; projections `scalarMean`, `vectorMean`, `rotorConsensus` (Markley
  eigen-mean via a faithful cyclic-Jacobi port — `eigen.ts`).
- **Cross-runtime parity vectors** (`test-vectors/observation-set-parity.json`):
  generated by `cliffy-protocols/tests/parity_vectors.rs` (which
  drift-guards: regenerated bytes must equal checked-in bytes), consumed by
  tsukoshi's vitest with **exact-equality** assertions — the determinism
  contract ("equal sets ⇒ bit-identical projections") now spans the
  language boundary. 11 cases × **raw insertion-order permutations**
  (replayed via insert AND split-merge), including the fossilized
  annihilation oracle and a signed-zero wire case.
- **TS→Rust wire ingestion** (`test-vectors/ts-emitted-wire.json`):
  tsukoshi's `ObservationSet.toWireJson()` (bit-faithful: -0 → "-0.0",
  integer floats → "3.0", non-finite → "null" — matching serde_json's
  semantics) is drift-guarded in vitest and ingested by
  `cliffy-protocols/tests/ts_wire_ingestion.rs`, which asserts the -0.0
  sign bit, max-safe seq keys, and projection bits survive into Rust.
- `cliffy-tsukoshi`: **input-domain enforcement** mirroring Rust's parse
  domain — participant ids are validated hyphenated UUIDs, canonicalized
  to lowercase (case aliases can no longer key distinct entries); `seq`
  and clock counters are bounded to `[0, 2^53−1]` (RangeError beyond;
  Rust side gains `MAX_CROSS_RUNTIME_SEQ` + `debug_assert`). Sets now
  **own their contents**: insert clones + deep-freezes, so caller-side
  mutation cannot rewrite merged replicas.
- `cliffy-tsukoshi`: `eigen.ts` skip floor corrected to `2 ** -1022`
  (`f64::MIN_POSITIVE`; `Number.MIN_VALUE` is 2^-1074 — review round 1),
  with the regression matrix pinned bit-exact on both runtimes.
- CI: `tsukoshi-checks` job — typecheck (`tsc --noEmit`), build, and vitest
  now gate every PR (the typecheck script existed but never ran in CI).
- **Review round 2+3 hardening** (PR #342): the cross-runtime wire gained
  SUPPORTED entry points — `ObservationSet::to_json_string` /
  `from_json_str` (Rust) twinning tsukoshi's `toWireJson` / `fromWireJson`.
  `from_json_str` enforces the shared integer domain (seq and clock
  counters ≤ 2^53−1; `WireError::OutOfDomain`) and parses bit-faithfully:
  `serde_json` is a real dependency with `float_roundtrip` (the default
  parser misrounds e.g. 2.3318716180463287e-130 by 1 ulp; feature
  unification carries correct rounding to downstream graphs — verified
  with a scratch consumer). Native serde `Deserialize` remains the
  Rust-only persistence domain with full u64 (seq beyond the bound
  round-trips through serde but is rejected at the wire entry point). The
  signed-zero case pins the input payload's sign bit (the laundered mean
  cannot); Rust-side split-merge replay is persistent in the drift guard.
- Docs: crate READMEs, CONTEXT.md, and the wasm README rewritten to the
  post-salvage surface; `archive/` and `examples/archive/` carry explicit
  historical banners.


## [0.4.0] — 2026-09-10

### Removed (breaking — the Phase 1 cutover)

- `cliffy_protocols::GeometricCRDT`, `GeometricOperation`, `OperationType`,
  `geometric_mean` (crdt module) — the deprecated unsound machinery
  (annihilating merge, colliding op ids). Superseded by `ObservationSet` +
  deterministic projections, which landed in #312.
- `cliffy_protocols::GA3Lattice` — the magnitude-dominance join
  (`join(+1,−1) = cosh(1)`); `ComponentLattice` remains as the sound floor.
- `cliffy_protocols::consensus` module (built on the broken machinery;
  Phase 2 rebuilds consensus on the sound floor).
- WASM: `GeometricCRDT`/`GeometricOperation`/`OperationType` bindings →
  replaced by `ObservationSet` (observeScalar/observeVector/observeRotor,
  merge, scalarMean, vectorMean, rotorConsensus).

### Changed

- **npm: org migration** — `@cliffy-ga/core` → **`@industrialalgebra/cliffy-core`**
  and `@cliffy-ga/tsukoshi` → **`@industrialalgebra/cliffy-tsukoshi`**
  (Schubert-pattern `@industrialalgebra` org; `@cliffy-ga` retired for
  0.4.0+). Examples now consume the local wasm artifact via `file:` deps —
  builds no longer depend on registry state.

- **Toolchain: nightly-first** (operator decision 2026-08-27, test-driving
  the 2026 Rust toolkit). `rust-toolchain.toml` pins
  `nightly-2026-08-14` +`rust-src` — date-pinned because floating nightly
  1.100.0 (2026-08-25) hits a rustc trait-solver recursion overflow on
  wgpu's `Send` chains in clippy builds (stable unaffected; re-float when
  it clears). CI lints on the pinned nightly via file-driven installs
  (`dtolnay/rust-toolchain@master`) and tests on **stable + floating
  nightly** lanes via `RUSTUP_TOOLCHAIN` override — the library stays
  crates.io-compatible and regressions surface in CI first. Aligns with
  amari/minuet/Kagome CI convention.
- **wgpu 29 → 30** — unblocks dependabot #275; two API fixes
  (`apply_limit_buckets: false`, `get_mapped_range` → `Result`); clears the
  doc future-incompat warning.
- **CI: cargo-nextest** for unit/integration tests (faster, retries);
  doctests stay on `cargo test --doc` (nextest doesn't run them).
- All cargo-invoking workflows install the toolchain from
  `rust-toolchain.toml` (`dtolnay/rust-toolchain@master`).
- **License: MIT → Apache-2.0** (operator decision 2026-08-27, per IA
  ecosystem standard). LICENSE file added; all crate manifests and the 39
  source files carry Apache-2.0 SPDX identifiers. Published npm artifacts
  ≤ 0.3.1 remain MIT as shipped.
- Repository URLs updated `justinelliottcobb/Cliffy` →
  `Industrial-Algebra/Cliffy`.
- `rust-toolchain.toml` pins `stable` + rustfmt/clippy.
- CI: clippy now runs `--all-features`; crate publishing is tag-driven
  (`v*` tags), matching the IA release contract.

### Added

- CONTRIBUTING.md with the CLA requirement and the verification matrix.
- This CHANGELOG, backfilled from git history.

### Added

- **`flake.nix` devShell** — NixOS-native development environment with the
  2026 toolkit tools (bacon, cargo-nextest, cargo-seek, watchexec,
  rust-analyzer; toolchain via `rust-toolchain.toml`). No devenv.
- **`cliffy-core` propagation benchmarks** (criterion) — subscriber fan-out,
  map-chain depth, and raw `set` floor: the v0.5.0 hot-path profiling
  groundwork. `benchmarks.yml` now exercises core, not just gpu.
- **Clippy teeth** (2026 toolkit test-drive, PR B): `[workspace.lints.clippy]`
  with `pedantic`/`nursery` denied and the panic-family set
  (`unwrap_used`, `expect_used`, `panic`, `panic_in_result_fn`, `todo`,
  `unimplemented`, `unreachable`, `indexing_slicing`, `string_slice`,
  `unchecked_time_subtraction`, `exit`) denied across all six crates;
  `clippy.toml` allows panicking helpers in tests. ~526 findings resolved:
  176 `#[must_use]`, 110 `use_self`, lock-poisoning unwraps eliminated by
  moving `GeometricState`/`EmergentRegistry` to `parking_lot::Mutex`,
  indexing → iterator/`get` rewrites, ID counters → `saturating_add`,
  `# Errors` doc sections on every public `Result` fn, by-value args →
  references. Curated, commented allows where library reality warrants
  (GA operator arithmetic, FMA rewrites, async-by-design GPU/consensus
  traits, numeric casts).

### Deprecated

- `cliffy_protocols::GeometricCRDT` and `geometric_mean` (crdt module):
  the geometric merge is mathematically unsound — merges annihilate to
  `GA3::zero()` (dead replay loop), op IDs collide across replicas, and the
  exp-mean is not a mean on the manifold. Verified 2026-08-25; see
  [the salvage plan](docs/plans/2026-08-26-geometric-crdt-salvage.md).
  Superseded by `ObservationSet` in the v0.4.0 cycle. The wasm
  `GeometricCRDT` wrapper carries the same deprecation.
- `cliffy_protocols::GA3Lattice`: the magnitude-dominance join violates the
  join-semilattice hull property (`join(+1, -1) = cosh(1)`). Use
  `ComponentLattice` (componentwise max/min) — the boring, correct floor.
  `VectorClock` and the FRP core are unaffected.
- npm: deprecation draft for `@cliffy-ga/core` prepared at
  `docs/deprecations/@cliffy-ga-core.md` — **operator approval required
  before executing**.

## [0.4.0] — Planned

The salvage + typed-algebra cycle: `ObservationSet` CRDT (G-Set semantics),
rotor consensus projection (Markley eigen-mean), value-oracle tests ported
from the 2026-08-25 probes, Amari 0.23 typed primitives. See the
[salvage plan](docs/plans/2026-08-26-geometric-crdt-salvage.md) and the
[modernization handoff](docs/handoff/2026-08-27-modernization-session.md).

## [0.3.1] — 2026-03-03 (npm only)

Dependency updates; published to npm as `@cliffy-ga/core@0.3.1` (last
publish 2026-03-03).

> **Durable tag mapping** (Phase 0 record): **no git tag exists for 0.3.1.**
> The version fields were bumped in PR #171 (commit `4021016`, merged
> 2026-03-03); the npm tarball was published from that state. This entry is
> the canonical mapping — a retroactive tag was deliberately **not** created
> because publishing is now tag-driven and a `v*` tag on that commit would
> fire a crates.io publish that has never happened.

## [0.3.0] — 2026-03-02

Tagged `v0.3.0` (`af98067`). Amari 0.19.0 across the workspace (typed
rotors/vectors/bivectors available), enhanced `cliffy-protocols` CRDT and
consensus, Dependabot enabled, all packages bumped to v0.3.0.

## [0.2.0] — 2026-02-21

Tagged `v0.2.0` (`9853402`). P2P sync over WebRTC with peer discovery,
delta encoding for efficient state transfer, Vite plugin, scaffolding
templates, and the p2p-sync / document-editor / multiplayer-game examples.

## [0.1.2] — 2026-02-05

Tagged `v0.1.2` (`19af99a`). `@cliffy-ga/core` npm polish: GA-inspired
`wedge`/`Blade` combinators (replacing `combine3`/`combine4`),
`Behavior::project`/`select`, `.blend()` interpolation; examples suite
expansion.

## [0.1.0] — 2026-02-04

Tagged `v0.1.0` (`7cf93ca`). First public release: core FRP primitives
(Behavior/Event/combinators), WASM bindings with Algebraic TSX, distributed
state protocols (CRDT, sync, storage), geometric testing framework, GPU
acceleration, 13 example applications, PureScript bindings, `create-cliffy`
CLI.

---

### Release-notes footnote: the dropped 0.3.2

A `release/v0.3.2` maintenance branch was drafted (2026-03, carrying repo
URL updates and a version bump) but never merged or tagged. On 2026-08-27 it
was **intentionally dropped** (operator decision): its unique content was
folded into the modernization PRs and the next release targets **0.4.0**
(the CRDT-salvage cycle). The branch was deleted after the fold.
