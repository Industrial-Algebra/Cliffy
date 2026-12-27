# Changelog

All notable changes to Cliffy are documented here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[SemVer](https://semver.org/).

## [Unreleased]

### Changed (WS-L — `cliffy-loadtest` salvation, "The Instrument That Was Never Run")

- **The simulator is an `ObservationSet` client.** Until now it merged raw
  GA3 values with `(a + b) / 2` under the doc comment "CRDT merge via
  geometric mean" — the non-semilattice doctrine the Phase 1 salvage
  executed, *reimplemented inline* in a crate that never imported the
  deleted API and so was invisible to the reference-based deletion audit
  (RABBIT_HOLE_2026-10-16: the third resurrection axis). Each replica now
  holds the salvaged CRDT; merge is union; `converged` means every replica
  holds exactly the union of all emitted observations (the value oracle),
  with bit-identical projections. "Divergence" is now the missing fraction
  of that union — a quantity with a meaning — not a distance to user 0.
- **Sync ships anti-entropy deltas.** New `ObservationSet::delta_from` /
  `merge_delta` in `cliffy-protocols` (proven equal to full merge;
  up-to-date peers exchange nothing). The simulator version-gates pairs so
  steady-state rounds are O(n²) integer compares — the pre-WS-L sync cloned
  every replica's full set into every peer (cubic; `scale_1000` never
  finished). Results move replica sets out of the simulation rather than
  cloning them (a 10k-replica run holds one copy, not two).
- **Scenarios are emit-then-converge.** `run_until_converged(timeout,
  ops_per_user)` spends the emission budget up front and gossips to
  quiescence — the shape a collaborative session actually has, and the only
  shape where "converged" is a terminating claim. The old
  `run_until_convergence` emitted forever while syncing and could never
  converge under any loss.
- **`cliffy-test` wired for real** (`SimulationResult::verify_replicas`):
  per-replica invariants on end state in cliffy-test's own vocabulary —
  the dependency was declared and never used.
- **Real scale tests.** `tests/scale.rs`: `scale_100`, `scale_1000`,
  `scale_10000` — `#[ignore]`d, named for their CI selectors, asserting
  the oracle. CI's `|| true` / `continue-on-error` belts are gone;
  `scripts/assert-scale-selectors.sh` fails the job if any selector
  matches zero tests — and now asserts each tier's `--exact` selector
  resolves to exactly ONE test, because a bare `scale_100` also matches
  `scale_1000`/`scale_10000`/`scenario_scale_100_and_1000_converge` (the
  first CI run of this job ground the 1000-user full mesh inside its
  "100-user" step and was cancelled at the job timeout). The job runs on
  PRs that touch the instrument (it was main/develop-only, so this PR's
  own subject could merge with the job skipped — a green check that ran
  nothing). **First measurements ever** (`--exact`, reference machine):
  100 users ~0.06 s; 1,000 users (full mesh) ~2 s / 1 round; 2,000 users
  (hierarchical gossip, fanout 10) 7 rounds / ~5 s / ~3.2 GB; **10,000
  users 8 rounds / ~2.5 min / ~68 GB** (local only — see below). Full
  mesh is infeasible at 10k (~2×10⁸ first-round delta entries) — reported,
  not hidden.
- **Memory at the founding number (a finding produced by the
  instrument):** a replica's `ObservationSet` costs **~240–300 bytes per
  held entry** (measured on the set alone: 243 B/entry at the simulator's
  key distribution, 301 B/entry for one 4M-entry set), and the simulator's
  synchronous round clones every set into a snapshot, so the process
  approaches 2× the sets while a round runs. At 10,000 users × 2
  observations (2×10⁸ entries) the process peaked at ~68 GB, which
  OOM-kills a 7 GB CI runner. `scale_2000` is CI's ceiling; `scale_10000`
  is the local measurement of the founding number. It is a first
  quantitative argument for delta-retention and sparse (WS3) designs.
- Dead dependencies dropped from `cliffy-loadtest`: `tokio` /
  `tokio-test` (nothing was async; the README's async builder was
  fiction), `amari-core` (made dead by this very change — the simulator
  no longer holds GA3), and the pre-existing phantoms `cliffy-core` and
  `instant` (the code uses `std::time::Instant`). README rewritten against the shipped API and made
  falsifiable (`tests/readme_samples.rs` compiles and runs every sample);
  its "License: MIT" corrected to Apache-2.0.

### Fixed (0.4.0 record — `cliffy-loadtest`)

- The 0.4.0 release touched `cliffy-loadtest` — seven files, +136/−71 —
  without reaching its simulator's merge: at the `v0.4.0` tag,
  `SimulatedUser::merge` still read `(a + b) * 0.5` under the doc comment
  "CRDT merge via geometric mean" (`cliffy-loadtest/src/simulator.rs:116-120`
  at that tag). The crate's version said 0.4.0, the salvage release, while
  its merge predated the salvage. This is the first release in which the
  crate's content matches its version's identity. The per-crate diff, not
  the version number, is the record of what a release contains.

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
