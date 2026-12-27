# Review Contract — PR #366 Round 3 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract. Library code
  was last touched by `9c03f72` (a rustdoc paragraph and one test); test-only code by
  `35554a6`; `001ed3b` and the contract commit change CHANGELOG / BACKLOG / this file
  only. Cumulative diff: `git diff 9cc98eb...HEAD`.
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim) and the ambiguity footer. Post BEFORE triage.
- **Round**: 3 of a **breaker of 12** (operator value 2026-10-13). Convergence = a round
  with zero P1/P2.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup.
- **Your clone and evidence**: `/tmp/review-wsa-r3/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r3/evidence/`. Never write inside `/home/lucien/working/…` or
  `/tmp/ws-a-probe` (the author's checkouts), never push, never modify the PR branch.
  Retain every probe (source, command, environment, original output) under the
  evidence directory. From a local clone, `gh` needs `GH_REPO=Industrial-Algebra/Cliffy`.
- **Prior record (settled stays settled — a finding with a recorded disposition is
  not re-raised without new evidence: a new reproduction or a changed line):**
  round-1 summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8129981210>;
  round-2 review body (findings index, claims verdicts, the ambiguity footer)
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#pullrequestreview-6523725325>;
  round-2 triage summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8131774320>
  (a conversation comment — its content is the table below). The 21 round-2
  dispositions are replies on their inline threads, IDs `5068743107` … `5068744456`,
  each opening with the reviewer pair that produced the round.
- **Context**: the authoring session is the PR's author and has a stake in the PR
  being right. **Its triage of round 2 is not evidence.** Twenty-one dispositions are
  posted on the round-2 threads; each asserts a replay and a fix. The value of this
  round is (a) in re-deriving a sample of them yourself, and (b) in attacking the
  claims and the **policy decisions** below — several of them depart from the fix
  round 2 suggested, on purpose, and say why.

## What happened since round 2 (`9f9afd0`)

Round 2 returned **8 P1, 8 P2, 5 P3** — not converged. All 21 were replayed before
any fix; each has a RED test on the reviewer's values unless it is a documentation
finding. Thirteen commits, in order:

| commit | findings | what it does |
|---|---|---|
| `9a3b2e7` | R2.1, R2.9 | The wasm32 integration target compiles (it had 16 errors on `develop`, 17 here, and registered zero tests); two tests converted to `#[wasm_bindgen_test]` + `run_in_browser`; the two CI WASM steps lose `continue-on-error`. |
| `7bea2c5` | R2.2, R2.3, R2.4, R2.11 | `StateDelta::between` returns `Result`, refusing unrepresentable pairs; `FIDELITY_TOLERANCE` is relative (no absolute source floor); log-ratio as a difference of logs; `apply_delta` refuses any non-finite result and any non-normal compressed factor, for every encoding. |
| `ee3c57d` | R2.5 | `MemoryStore`'s cached state is gone — the log is the only source of truth; `append_operation` validates against the replayed state and refuses with `DeltaApplyError::NoState` when unseeded; `compact()` snapshots the replayed state. |
| `1578396` | R2.7 | `Rotor::from_bivector_angle` normalizes the plane with `unit_coefficient_norm`. |
| `d62bbc7` | R2.10, R2.6 (Rust side), A5 policy | `RotorObservation::as_unit` — one robust normalization for consensus, result, typed conversion and wasm ingress; `to_amari_rotor` uses `atan2(‖axis‖, w)`. |
| `1c94877` | R2.8 | `MagnitudeConstraint::project` and the wasm `Manifold` mirror land on the sphere at any scale, through both public surfaces. |
| `255cc2a` | R2.6 | `cliffy-tsukoshi`: `rotorAsUnit`, `isDegenerateRotor`, `ROTOR_NORMALIZATION_FLOOR`; shared vector `rotor_scale_invariant`. |
| `1222f19` | R2.15 | A rare invariant's `verified` is the estimator's verdict, nothing else. |
| `c725010` | R2.13 | One dead zone (`MIN_SEPARATION`) for the spring, local forces and collisions alike. |
| `1324890` | R2.11, R2.17, R2.18, R2.21 | Rustdoc says what is measured: the unit-norm's guarantee and accuracy (the review's 200,000-probe stress is a test), the reflection fallback's history, the delta encodings, no `since` on the deprecation. |
| `9c03f72` | author note | The typed rotor reproduces the consensus to rounding — stated and tested. |
| `35554a6` | R2.1 follow-through | Four wasm tests that asserted nothing now assert. |
| `001ed3b` | R2.6, R2.11–R2.16, R2.18 | CHANGELOG and BACKLOG restated from the round-2 measurements. |

## Dispositions of round 2 (all 21; each is also a reply on its thread)

| id | sev | disposition | commit | test / evidence |
|---|---|---|---|---|
| R2.1 | P1 | fixed | `9a3b2e7`, `35554a6` | wasm lane: Chrome and Firefox, lib 2/2, integration 44/44; `cargo test -p cliffy-wasm --target wasm32-unknown-unknown --no-run` exits 0 with no warning |
| R2.2 | P1 | fixed | `7bea2c5` | `a_delta_either_reconstructs_its_target_or_is_refused` (`cliffy-protocols/src/delta.rs:531`) |
| R2.3 | P1 | fixed | `7bea2c5` | `compressed_delta_with_unrepresentable_factor_is_refused`, `direct/…` rows in the differential run |
| R2.4 | P1 | fixed | `7bea2c5` | same table: `1e-11 → 1e-20` and `1e-11 → 1e-30` are `Compressed`, 4 and 21 ulp |
| R2.5 | P1 | fixed (breaking: unseeded appends are refused) | `ee3c57d` | `compaction_snapshots_the_log_not_a_cache` (`storage.rs:636`) and siblings |
| R2.6 | P1 | fixed, **policy departs from the suggested fix** (D1) | `d62bbc7`, `255cc2a` | `rotor_scale_invariant` parity case; Rust ingests the fixture's own JSON text and TS replays it five ways, bit-identical |
| R2.7 | P1 | fixed | `1578396` | `from_axis_angle(MAX, MAX, 0, π).transform(e3) = −1` |
| R2.8 | P1 | fixed | `1c94877` | `projection_lands_on_the_manifold_at_any_scale` (`cliffy-test/src/manifold.rs:320`), `magnitude_projection_lands_on_the_manifold_at_any_scale` (`cliffy-wasm/src/test.rs`) |
| R2.9 | P2 | fixed | `9a3b2e7` | `#[wasm_bindgen_test]` at `cliffy-wasm/src/protocols.rs:426,444`; `wasm-bindgen-test-runner … --list` is non-empty |
| R2.10 | P2 | fixed, **policy departs** (D1) | `d62bbc7` | `typed_rotor_reproduces_the_consensus_to_rounding` (`cliffy-protocols/src/projection.rs:216`) |
| R2.11 | P2 | fixed (docs) | `7bea2c5`, `1324890` | the nonparallel pair `1 → (1e-20, 5e-21, 0)` pinned as refused; "smaller payloads" removed |
| R2.12 | P2 | fixed (docs) | `001ed3b` | re-measured with the review's harness + an exact oracle; see C1–C3 |
| R2.13 | P2 | fixed, **policy decision** (D2) | `c725010` | `coincident_cells_exert_no_local_force`, `colliding_cells_separate_only_outside_the_dead_zone` (`physics.rs:893,921`) |
| R2.14 | P2 | fixed (diagnosis; repair is follow-up per Q5) | `001ed3b` | replayed at HEAD; BACKLOG entry restated |
| R2.15 | P2 | fixed, **policy decision** (D3) | `1222f19` | `rare_verified_is_the_estimators_verdict` (`invariants.rs:535`) |
| R2.16 | P2 | fixed (docs) | `001ed3b` | CHANGELOG:159–165 |
| R2.17 | P3 | fixed (docs + tests) | `1324890` | `test_unit_coefficient_norm_unrepresentable_components_round_to_zero` (`geometric.rs:408`), `…_accuracy_is_a_few_ulps` (`:430`) |
| R2.18 | P3 | fixed (docs) | `1324890`, `001ed3b` | `transforms.rs` rustdoc;  |
| R2.19 | P3 | tracked, not fixed here | `001ed3b` | BACKLOG entry |
| R2.20 | P3 | tracked, not fixed here | `001ed3b` | BACKLOG entry |
| R2.21 | P3 | fixed, **neither suggested form passes the gate** (D5) | `1324890` | `cliffy-core/src/state.rs:167` |
| C4 (in body) | — | tracked | `001ed3b`+ | a tiny `Force` direction is no longer annihilated — right for an intentional direction, an accidental residue can kick a cell; stated in the CHANGELOG and open in BACKLOG |
| C6 (in body) | — | tracked | `001ed3b`+ | a replay error carries no operation context; BACKLOG |
| gates (in body) | — | tracked | `001ed3b`+ | the 14 cargo manifest warnings; BACKLOG |

## Policy decisions — attack these; do not assume them

The review's suggested fix was read and, in five places, deliberately not taken. Each
is a judgement the round should test, not accept.

**D1 — a finite, non-zero rotor observation is a rotation, whatever its magnitude.**
Round 2 (R2.6, R2.10) suggested keeping the Rust refusal of `(0, MAX, MAX, 0)` and
mirroring the *skip* in TypeScript. The author instead treats a rotor observation as a
quaternion up to scale: `as_unit` normalizes robustly, so `(0, MAX, MAX, 0)` is a
180° turn about `(1, 1, 0)`, `(2, 0, 0, 0)` and `(1, MAX, MAX, 0)` are the identity,
and `is_degenerate` is exactly the complement — zero, non-finite, or a true norm
below `1e-12` (`cliffy-protocols/src/observation.rs:109,127,157`). Ground: the
consensus's own contract normalizes its inputs, and a rotation whose only record is
its scale is still a rotation; refusing it discards information the wire carried.
Cost: the ingress no longer refuses that observation. Is "up to scale" the right
contract for a wire observation, or should scale carry meaning?

**D2 — one dead zone for every pair interaction in `cliffy-alive`.** `MIN_SEPARATION
= 1e-14` (`physics.rs:23`) now gates the spring, the local forces (`:593`) and the
collisions (`:671`): a pair at or below it is "coincident" and nothing happens between
its cells. Round 1 gave only the spring that zone; round 2 showed the local forces
had turned on at `1e-15` (and down to `5e-324`). Ground: on `develop` all three gates
were `distance > 0.0` behind a pruned `magnitude()` that returned exactly `0` below
`1e-14` — one accidental zone; the layer now names it once. Cost: a colliding pair at
`1e-300` is no longer pushed apart (round 1's head did; `develop` did not — its
pruned normal left it stuck), and exactly coincident cells are the same case as nearly
coincident ones. The alternative — resolve collisions below the zone along a
direction that carries no information — was rejected; say so if you disagree.

**D3 — `verified` is the estimator's verdict and nothing else.** The review offered
two routes (describe the empirical rule, or require `Verified`). The author took the
second: `cliffy-test/src/invariants.rs:323`. Consequence: `invariant_rare!`'s test
moved from 100 to 1,000 samples, because at bound 0.1 the estimator's upper bound is
0.1358 at 100 clean samples — `Inconclusive` — and the old raw comparison reported
`verified` anyway. Is requiring the estimator right for a *test-construction* API,
where a conservative verdict turns a passing test red?

**D4 — an unseeded `append_operation` is refused, not kept pending.** Round 2 (R2.5)
offered "refuse appends without a state or keep them explicitly pending". The author
refuses (`DeltaApplyError::NoState`, `storage.rs:268`). Ground: a pending operation
that no state can validate is a promise the store cannot keep. Cost: breaking for any
caller that appended before the first snapshot. `MemoryStore` is the only
in-workspace implementor; are there others downstream that this breaks silently?

**D5 — no `since` on the deprecation, by item-local allow.** Round 2 (R2.21) asked
for an unversioned note or `since = "TBD"` "if the lint policy permits". It does not:
stable 1.101's pedantic `deprecated_attributes_without_since` is denied workspace-wide,
and `TBD` fails its `deprecated_semver` sibling; the pinned nightly's clippy predates
that lint, so it cannot even be named without `unknown_lints`. `state.rs:167` carries
both allows, with the reason, to be dropped in the release PR that sets the number.
`since = "0.4.0"` would be false — 0.4.0 is published without the deprecation.

## Claims under scrutiny (verbatim from the CHANGELOG at HEAD; line numbers machine-checked at `001ed3b`)

### The differential, re-measured (R2.12)

**C1.** "`Rotor::from_axis_angle`: 0/36 probe rotors changed." ()
**C2.** "`Rotor::to_amari_rotor`: 7/36 rotors (18 coefficients) differ from `develop`,
all within 15 ulp. Against the exact conversion of the same quaternion (80-digit
oracle): 14 coefficients more accurate, 4 less (worst 1.9e-15 relative), 126 equal."
()
**C3.** "`RotorObservation::to_amari_rotor`: 28/36 rotors (69 coefficients) differ.
38 within 16 ulp; 10 where `develop` printed `0.0` … 20 at angles 0.1 and `1e-6` …
(4.4e-5 relative at `1e-6`) … 1 at angle π … Oracle: 58 more accurate, 75 equal, 11
less — those 11 within 4.8e-16 relative." ()
**C4.** "`GeometricState::magnitude` → `coefficient_norm`: 13/22 probe inputs differ;
with both results finite, 11/19 …" ()
**C5.** "The parity *fixture*'s 11 existing cases are byte-stable" ().

The oracle is the author's own (80-digit decimal; `/tmp/wsa-backup/r2/diff/oracle.py`,
inputs the review's probe reconstructs). **Re-derive C3 with your own reference.** The
head-side probes are adapted copies of round 2's (`attack-head.rs`, `probe-head.rs` in
the same directory, diffs against the review's files retained) because `between` and
`to_amari_rotor` changed shape; the base side runs the review's files unmodified
against `develop` (`9cc98eb`; four file hashes checked).

### Alive (R2.13)

**C6.** "the spring is bit-identical at all 13 probe separations (the eleven of round
1, `0` … `1`, plus `next_up(1e-14)` and `2`), and collisions agree at every
axis-aligned separation. Local forces differ at exactly `1e-14` only … Both differ for
diagonal displacements with distance in `(1e-14, √2·1e-14]` whose components are all
below `1e-14`: `(7.1e-15, 7.1e-15)` gets no force and no collision resolution there …
and both here." ()

### Deltas and storage

**C7.** "`StateDelta::between` returns `Result`: it chooses the encoding that
reconstructs the target — every coefficient within `FIDELITY_TOLERANCE` (1e-10,
relative to the target's largest coefficient; additive wins ties…) — or refuses the
pair" (CHANGELOG:130–134)
**C8.** "`apply_delta` and `DeltaBatch::apply_to` return `Result` and never mutate on
failure" (CHANGELOG:142)
**C9.** "`Compressed` has the **same serialized size** as `Additive`, and no
per-component, bit-exact, few-ulp or smaller-payload guarantee is made for it"
(CHANGELOG:145)
**C10.** "`MemoryStore` no longer caches a current state beside the log" and
"**Breaking for implementors and callers of `GeometricStore`:** …" (CHANGELOG:150–165)

### Rotors, both runtimes

**C11.** "`RotorObservation::as_unit` is the one normalization — the ordinary path bit
for bit, over- and underflow settled by the largest component" (CHANGELOG:99–100)
**C12.** "The typed rotor reproduces the consensus to rounding and no better … one ulp
in a component, a `6.1e-17` scalar for an exact half-turn, `±0.0` signs — stated and
tested" (CHANGELOG:111–115)

### Statistics, lane, lint

**C13.** "A rare invariant's `verified` is the estimator's verdict and nothing else"
(CHANGELOG:181)
**C14.** "**wasm lane in headless Chrome and Firefox — lib 2/2 and integration 44/44 in
each, zero rustc warnings on the wasm32 target**" (CHANGELOG:200)
**C15.** "9 of the review's 200,000 probes above one epsilon, none above two — a test
now" (). The test pins the count at exactly 9.

## Open questions (answer; do not assume)

- **Q1** (round 2: unverifiable — no approved next tag). The deprecation carries no
  `since` (D5); the CHANGELOG sits under `[Unreleased]`. Anything further to say here?
- **Q2** (round 2: keep the inherited floor as compatibility policy; a UI redesign
  should relate a smooth ramp to cell scale and timestep). Kept — and extended, by D2,
  from the spring to every pair interaction. Is that extension also compatibility, or
  is it a new policy that needs its own justification?
- **Q3** (round 2: verified — no automatic producer or consumer; a peer can carry a
  `DeltaBatch` via `SyncPayload::DeltaResponse`, application is the caller's). Settled
  per the operator: the encodings stay.
- **Q4** (round 2: do not merge ahead of TS parity for accepted observations; coordinate
  delta semantics before advertising interop). The rotor parity is landed with this
  change (C11, the shared vector). The tsukoshi **delta** mirror is a specific BACKLOG
  entry now, not the generic compression item. Does #366 merge ahead of it?
- **Q5** (round 2: verified — precision repair is follow-up; correct the diagnosis
  now). Done (BACKLOG:62): the loss is in `angle()` — `2·acos(scalar)` — and the repair
  is `2·atan2(‖B‖, scalar)`, the same change #366 made for observations. It is one line
  and it is *not* in this PR, by the agreed scope. Confirm or overrule.
- **Q6** (new). C12: the typed rotor and the consensus of the same observation differ
  by rounding, by construction (amari 0.25 has no component-wise rotor constructor). Is
  a stated, tested one-ulp gap acceptable for a `to_amari_rotor` whose callers are
  tests and conversions, or must the two agree bit for bit before merge?

## The author's own record for this round

Stated so the round can weigh it, not to pre-empt it.

- **A false claim was withdrawn.** Round 1's disposition of A5 said the binding test
  "runs in CI's browser suite". It did not: the target did not compile and the step
  soft-failed (R2.1, R2.9). Round 1's remedy for A5 — refuse `(0, MAX, MAX, 0)` as
  degenerate — was also wrong, and round 2's reviewer found it splitting the runtimes.
- **Two commits were made before clippy was read** (both caught at once, both amended
  before push): `too_many_lines` in `parity_vectors.rs`, and the `since` lint that D5
  documents. A third commit message claimed a test "checks the bound" before it did;
  the assertion was added and the commit amended.
- **The alive paragraph of the CHANGELOG was corrected three times by measurement**:
  the spring's sample list, "collisions differ at `1e-14`" (they do not), and "just
  outside the dead zone" (develop's stuck collisions are in the diagonal sliver, not
  at axis-aligned separations). The final text is what the paired runs show.
- **What was not done**: R2.19 and R2.20 are tracked, not fixed; A6's repair is not in
  this PR; `verify_with_smt` keeps its name.

## Verification you should run (and retain output for)

```bash
cd /tmp/review-wsa-r3/repo && git rev-parse HEAD && git status --porcelain
cargo fmt --all -- --check
cargo +nightly-2026-08-14 clippy --workspace --all-targets --all-features -- -D warnings
RUSTUP_TOOLCHAIN=stable cargo clippy --workspace --all-targets --all-features -- -D warnings   # stable is 1.101.0
cargo +nightly-2026-08-14 nextest run --workspace        # author reports 360 passed
RUSTUP_TOOLCHAIN=stable cargo nextest run --workspace    # author reports 360 passed
cargo +nightly-2026-08-14 test --workspace --doc         # author reports 32 passed
RUSTDOCFLAGS="-D warnings" cargo +nightly-2026-08-14 doc --workspace --no-deps --all-features
cargo +nightly-2026-08-14 test -p cliffy-wasm --target wasm32-unknown-unknown --no-run   # exit 0, no warning
md5sum test-vectors/observation-set-parity.json test-vectors/ts-emitted-wire.json   # 680b14bdc60f3d9ad35f1d85bd6f8995 / 5f224136e322b0a9cefbf8e3fc5763a1
# the wasm lane, as CI runs it (drivers: `nix shell nixpkgs#chromium nixpkgs#chromedriver`, `nix shell nixpkgs#firefox nixpkgs#geckodriver`)
wasm-pack test --headless --chrome cliffy-wasm            # author reports lib 2/2, integration 44/44
wasm-pack test --headless --firefox cliffy-wasm          # author reports lib 2/2, integration 44/44
# TypeScript lane: build the package the way CI does — the root `npm run build` runs the post-build that adds `html.ts`
npm run build && cd cliffy-tsukoshi && npm ci && npm run typecheck && npm run build && npx vitest run   # author reports 174 passed
```

The author's gates, both lanes, at code HEAD `35554a6`: fmt clean; clippy 0/0; rustdoc
0/0; 360 nextest ×2; 32 doctests ×2; wasm lane as above; examples workspace typecheck
and 13 builds; `create-cliffy` build; fixtures as above. CI on the PR is the
independent check — read it, do not take these numbers. Note for a grep:
`continue-on-error` still appears twice in `ci.yml`, on `develop`'s scale-scenario
steps (lines 344 and 349, untouched here); the two WASM steps no longer carry it.

## Dispositions to re-derive (pick at least four; the round's weight is here)

- **R2.2–R2.4** (`7bea2c5`): `between(1.1e308, −8e307)` and `between(MAX, −MAX)` are
  `Err(Unrepresentable)` with the state untouched; `1e300 → 1` is `Compressed` and
  107 ulp from its target; `1e-11 → 1e-20` is `Compressed`, 4 ulp; `1e-11 → 1e-30` is
  `Compressed`, not `0.0`; `1 → (1e-20, 5e-21, 0)` is refused.
- **R2.3**: `apply_delta(1e300, compressed(−750))` is `Err(CompressedExpFailed)` and
  the state is still `1e300`; `apply_delta(10, compressed(709))` is
  `Err(NonFiniteResult)`.
- **R2.5** (`ee3c57d`): with auto-compact at 2, an unseeded `+1` is `Err(NoState)` and
  is not recorded; after `save_snapshot(1, clock0)`, `+1` then `+1` compacts to `3`.
- **R2.6 / D1**: with `(0, MAX, MAX, 0)` at nil UUID seq 0, Rust `to_json_string` →
  `from_json_str` → `rotor_consensus` and TS `ObservationSet.fromWireJson` →
  `rotorConsensus` agree bit for bit on the same bytes — and the answer is a 180°
  turn, not `null`.
- **R2.7 / R2.10** (`1578396`, `d62bbc7`): `from_axis_angle(MAX, MAX, 0, π).transform(e3)`
  gives `-0.9999999999999998` (rotor norm `1.0`; `develop` gave `3.7e-33`);
  `RotorObservation {2, 0, 0, 0}.to_amari_rotor()` is exactly the identity, and
  `{1, 1, 0, 0}` is the 90° rotation about `(1, 0, 0)` — both through `as_unit`.
- **R2.13 / D2** (`c725010`): two frictionless unit cells at `0` and `1e-15`, a local
  Gravity force, `step(1)`: velocities stay exactly zero; the same at exactly `1e-14`
  (where `develop` moved them); a colliding pair at `1e-300` does not move, at
  `2e-14` it separates to gap 1.
- **R2.15 / D3** (`1222f19`): `RareInvariant::new("r", 0.1, || TestResult::Pass).verify_with_smt(1)`
  is `verified == false`, `Inconclusive`, confidence `0.0`; at 100 samples still
  `false` (upper 0.1358); at 184 `false`, at 185 `true` (measured at HEAD).
- **R2.8** (`1c94877`): `cliffy_test::unit_sphere().contains(&unit_sphere().project(v(MAX, MAX, 0)))`
  and the wasm equivalent are `true`; a `1e-200` point projects onto the sphere too.
