# Review Contract — PR #366 Round 6 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract. Library
  behaviour was last touched by `c28599c`. After it: `8d3e436` (documents, one
  test in `delta.rs`, `tools/measure/`), `bacf223` (CHANGELOG,
  `tools/measure/README.md`), `efc5460` and `6ac43d1` (`delta.rs`'s documents and
  two tests' assertions and comments), and the contract commit (CHANGELOG,
  BACKLOG, this file). Cumulative diff: `git diff 9cc98eb...HEAD`; this round's:
  `git diff 53f8c9f...HEAD` — nine commits before the contract (listed below).
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim), your position on each policy decision, your answers to the
  open questions, and the ambiguity footer. Post BEFORE triage.
- **Round**: 6 of a **breaker of 12**. Convergence = a round with zero P1/P2.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup.
- **Your clone and evidence**: `/tmp/review-wsa-r6/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r6/evidence/`. Never write inside `/home/lucien/working/…` or
  `/tmp/ws-a-probe` (the author's checkouts), never push, never modify the PR branch.
  Retain every probe (source, command, environment, original output) under the
  evidence directory. From a local clone, `gh` needs `GH_REPO=Industrial-Algebra/Cliffy`.
- **Browser lane on this host:** wasm-pack's downloaded `chromedriver`/`geckodriver`
  do not start (NixOS); run `nix shell nixpkgs#chromium nixpkgs#chromedriver -c
  wasm-pack test --headless --chrome` and `nix shell nixpkgs#firefox
  nixpkgs#geckodriver -c wasm-pack test --headless --firefox` from `cliffy-wasm/`.

## Read this first: the trend, and where the weight is

Round 3 found 6 P1s, round 4 seven, round 5 eight. In rounds 4 and 5 most of them sat
in the previous round's own fixes, and round 5 found the author's model test — the
thing meant to stand behind the store — refusing most of its own ordinary appends
without noticing (R5.10), and the author watching a state roll back inside that test
and adjusting the model to it (R5.1). So this round is not "check the eighteen fixes".

1. **The store, as one object, a third time.** It has been restated once per round and
   has not yet survived a round. Its contract is in the module docs of
   `cliffy_protocols::storage` (D6 below quotes it). Do not take the author's model
   test as evidence of it: write your own sequences against the *public API*, from
   your own model, and include what the author's model cannot generate — an empty
   store used before its seed, a snapshot equal to a *retained* snapshot that is not
   the latest one, two snapshots in a row at the same prefix, compaction at every
   step, `max_snapshots` of 1 and of 100, the same delta delivered before and after a
   compaction, and a caller that saves the recovered state after every operation.
   Then remove each of the four rules in turn and confirm the in-tree tests and
   yours fail — `tools/measure/store/mutate.py` is the author's version of that, and
   its claim (eleven of twelve mutants killed, one equivalent through the public
   API) is yours to check.
2. **What this round's fixes newly made true.** Each landed within a day of this
   contract. They are listed under "What changed for callers"; the ones the author
   would attack first: `save_snapshot` and `append_operation` now replay the log
   since the latest snapshot on every call (cost, and what a huge log does);
   `is_checkpoint` compares states with `==` (`-0.0` equals `0.0`); a checkpoint
   must be reachable from the *latest* snapshot (an older retained snapshot's pair
   is refused once a newer one exists); `GeometricError::correction` changed its
   layout; `rotation_distance` is now bounded by `√2` by construction; the wall
   clock is a function pointer in the configuration, `0` on `wasm32`.
3. **The author's blind spots, which are the point.** Seven claims fell in rounds
   3–4 and three more in round 5, every one "stated as measured, not measured".
   Every number in the CHANGELOG that says *measured* now comes from code in the
   tree, and the table below says which. Reproduce any of them; one that does not
   reproduce is a finding, and one that contradicts what the code prints is a P1.
4. **A fresh pass over `git diff 9cc98eb...HEAD`.** Round 5's findings included
   three the author had not looked for — R5.3, R5.4, R5.16.

## How to reproduce the author's numbers — from the tree

Round 5's contract had a table of harness commands; two of its rows failed as written
(R5.16). This table replaces it. Every row was run by the author from a checkout at
`c28599c` or `8d3e436` (code identical) and printed what the last column says; the
recorded output of each is in the tree, under the tool's `recorded/` directory, named
by the revision it was produced at. `RUSTUP_TOOLCHAIN=nightly-2026-08-14` throughout.

| Number | Where it comes from | Command, from the repository root | Printed |
|---|---|---|---|
| 0/36 rotors, 12 more accurate / 6 less / 126 equal, 29/36 typed conversions, 61,950 / 29,053 / 122 grid coefficients | `tools/measure/differential/` (the round-2 harness, verbatim, with its exact oracle) | `tools/measure/differential/run.sh <checkout at 9cc98eb> <checkout at HEAD>` | `recorded/check-c28599c.txt` |
| 2.34375 / 2.5625 ε over 67,905 / 1,154,377 observations | `typed_rotor_sweep_measurements`, `cliffy-protocols/src/projection.rs` | `cargo test --release -p cliffy-protocols --lib typed_rotor_sweep_measurements -- --ignored --nocapture` (about 80 s) | four lines, error in ε and the count for each sweep |
| 4,749 distances and 4,129 verdicts differ between `649b002` and `c28599c` on 10,000 points at `1e-10` | `tools/measure/manifold/near.mjs` | build `cliffy-wasm/pkg` in each checkout (`npm run build`), then `node tools/measure/manifold/near.mjs <old> <new>` | `recorded/near-649b002-vs-c28599c.txt` |
| 11 of 12 mutants killed | `tools/measure/store/mutate.py` | `python3 tools/measure/store/mutate.py <checkout at HEAD>` (nextest per mutant) | `recorded/mutation-c28599c.txt` |
| Store and typed-conversion outputs on fixed inputs, at `649b002`, `53f8c9f` and `c28599c` | `tools/measure/history/` (the round-4 and round-5 probes, verbatim) | `tools/measure/history/run.sh <checkout> tools/measure/history/probes/<probe>.rs` | `recorded/<probe>.<revision>.out`, tables in `RECORDED.md` |

One target directory per checkout — run these without `CARGO_TARGET_DIR` set, or
with one per checkout. Two checkouts of this workspace built into one target
directory share artifacts, and the one whose files are older than the last build
in the other runs that other's code without rebuilding (found while writing this
contract; `tools/measure/README.md`).

The probes under `tools/measure/` are measurement code: verbatim copies of review
harnesses, not formatted, not linted, not in the workspace. Their outputs move by an
ulp with the platform's `libm`; the recorded ones are from the machine the reviews
ran on. Your own round-5 harness is under `evidence/r5/` in your evidence directory,
with its paths rewritten to the r6 clone; diff it against `/tmp/review-wsa-r5/evidence/r5/`
before trusting the rewrite.

## What changed since round 5 (`53f8c9f`)

- `5b67648` **fix(storage)**: a snapshot is a checkpoint the store verifies.
  `is_checkpoint` replays from the latest snapshot and accepts only a pair the log
  holds at a prefix; an empty store accepts any finite pair (the seed). New
  `DeltaApplyError::SnapshotNotFinite`. Pruning keeps the latest snapshot.
  `append_operation` checks the delta's shape, then uses the one replay rule
  (`step`). `VectorClock`'s `PartialEq`/`Eq` are by value. The module docs state
  the contract. The model test is rewritten: it predicts every outcome before the
  store is called, over 13 kinds of step, and asserts that each happened at least
  100 times (ordinary operations and checkpoints with no refusals).
- `b5baeba` **fix(storage)**: `MemoryStoreConfig::now_ms: fn() -> u64`; the system
  clock where there is one, `0` on `wasm32-unknown-unknown`. New
  `cliffy-wasm/tests/wasm_store.rs`: a store seeds, appends, recovers and compacts
  in the browser.
- `1b291d2` **fix(manifold)**: `GeometricError::correction` is in GA3 basis order
  (`from_multivector` via `std::array::from_fn`); the magnitude projection checks
  the candidate for finiteness, not the factor; the forbidden grades are measured
  by `norm_of`, a norm computed by the largest coefficient.
- `5337ab5` **fix(rotor)**: `rotation_distance` is
  `min(‖p − q‖∞, ‖p + q‖∞)` by value. The sweep's numbers are unchanged with it
  (checked, not assumed: `typed_rotor_sweep_measurements` is in the tree). The
  sampler's comment is corrected.
- `c28599c` **fix(wasm)**: `testRare().verified` is the estimator's verdict
  (`cliffy_test::invariants::rare_bound_is_verified`); `testRare` and
  `testImpossible` throw on zero samples. `verify_invariant!`'s doc says what it
  asserts.
- `8d3e436` **docs**: `is_applicable_to` says it is the prerequisite half only;
  "one part in `1e20`" and "the loosest accepted case" are gone; the CHANGELOG
  states the store's contract, the breaking list, the estimator rule in
  JavaScript, the round-5 record, and what moved at the tolerance (R5.15).
  `tools/measure/` is added.
- `bacf223` **docs(changelog)**: the adoption evidence, measured at `8d3e436`
  and again by the gate at `6ac43d1`; `tools/measure/README.md` warns that two
  checkouts built into one target directory share artifacts.
- `efc5460` **fix(delta)**: the excess over the fidelity bound, measured and
  pinned — the round-5 wording of R5.13 was itself stated, not measured
  (`5e-17` for `6.5e-17`; "`1e-20` when the deviation is `1e-30`").
- `6ac43d1` **test(delta)**: the 422-ulp example pinned; two test comments still
  said "loosest".
- The contract commit also carries: the CHANGELOG's browser-lane labels,
  corrected (they said lib 48/48 where the log says lib 2/2, `wasm_tests`
  48/48, `wasm_store` 2/2 — the author had labelled the wasm-pack output from
  memory); the round-4 record's "fails if any of its rules is removed",
  corrected; the BACKLOG's note on the remaining wall-clock calls, made exact.

## Dispositions of round 5 (all 18; each is also a reply on its thread)

| # | Sev | Finding | Disposition | Where |
|---|---|---|---|---|
| R5.1 | P1 | Compaction rolls back acknowledged ops (seed re-saved after a compaction) | Fixed. A snapshot must be a pair the log holds at a prefix reachable from the latest snapshot. | `5b67648`; `a_snapshot_from_before_the_compaction_frontier_is_refused`; model kinds `Stale`, `Checkpoint`; your `ordered.rs` at `c28599c` in `tools/measure/history/recorded/` |
| R5.2 | P1 | Snapshot claims a pending tick | Fixed: the clock must be a prefix clock of the history the store holds. | `5b67648`; `a_snapshot_may_not_claim_a_tick_a_pending_operation_brings`; kind `PartialClaim` |
| R5.3 | P1 | `max_snapshots: 0` leaves the store unseeded | Fixed: pruning never removes the latest snapshot. | `5b67648`; `pruning_never_removes_the_latest_snapshot`; the model uses retention 0 in a third of its sequences; mutant `retention` killed |
| R5.4 | P1 | Seed panics in a browser | Fixed: the clock is configuration; tested in both browsers. | `b5baeba`; `cliffy-wasm/tests/wasm_store.rs` (`a_store_seeds_appends_recovers_and_compacts_in_a_browser`, `snapshots_are_stamped_by_the_configured_clock`) |
| R5.5 | P1 | `rotation_distance` depends on the quaternion's sign | Fixed as you specified: the smaller of the two, by value. | `5337ab5`; `rotation_distance_does_not_depend_on_the_representative` (your pairs, 2,000 random pairs under four sign choices, bound `√2`) |
| R5.6 | P1 | Normal scale factor overflows the projection | Fixed: the candidate is checked. | `1b291d2`; `a_normal_factor_cannot_overflow_the_projection`; the browser test |
| R5.7 | P1 | Correction swaps `e3`/`e12` | Fixed: basis order, on both surfaces; a breaking change, disclosed. | `1b291d2`; `test_correction_is_in_basis_order`, `the_correction_is_in_the_layout_of_the_point`, `test_manifold_correction_layout_forbidden_grades_and_overflow` |
| R5.8 | P1 | Forbidden grades `1e-10` away verify Pass | Fixed: `norm_of`. | `1b291d2`; `a_forbidden_grade_is_measured_however_small_or_large` |
| R5.9 | P2 | Snapshot value trusted; NaN serialized as `null` | Fixed: value verified against the log; `SnapshotNotFinite`. | `5b67648`; `a_snapshot_whose_value_is_not_the_log_s_is_refused`, `a_snapshot_with_a_non_finite_coefficient_is_refused`; kinds `WrongValue`, `NonFinite` |
| R5.10 | P2 | Model test silently refused 6,521/7,239 appends | Fixed: the model predicts and counts; mutation check in the tree. The author's fault, twice over — see the record. | `5b67648`; `the_log_keeps_its_invariants_under_random_use`; `tools/measure/store/` |
| R5.11 | P2 | Append error precedence | Fixed: shape first, then the one replay rule; order documented. Not observable through the public API (`tick-preflight` is the equivalent mutant) — stated, not hidden. | `5b67648`; `GeometricStore::append_operation` docs |
| R5.12 | P2 | `is_applicable_to` disagrees with the store | Fixed: documented as the prerequisite half only, pinned with both refusals. | `8d3e436`; `test_delta_applicability` |
| R5.13 | P2 | "One part in `1e20`" overclaims | Fixed: deviation-dependent fraction; compressed form accepted for a pair one rounding off collinear. | `8d3e436`; `StateDelta::between` docs, CHANGELOG |
| R5.14 | P2 | "107 ulps is loosest" | Fixed: examples, not a bound; 422 at `1e300 → 1e-5` added. | `8d3e436` |
| R5.15 | P2 | Default-tolerance and JS verdict changes undisclosed | Fixed: disclosed with measured counts, and pinned on the JS surface. | `1b291d2`, `8d3e436`; `tools/measure/manifold/` |
| R5.16 | P3 | Two replay instructions fail | Fixed: measurement code in the tree; the table above was run. | `8d3e436`; this contract |
| R5.17 | P3 | Wrong sampler comment | Fixed. | `5337ab5` |
| R5.18 | P3 | Estimator policy differs between JS and assertion APIs | Fixed on the JS surface (D11); the macro documented, not changed (D12). | `c28599c` |

Your answers to round 5's questions were taken as written: Q1 by-value `Eq`; Q2 a
snapshot must be replayable from the log or derived locally, a peer's snapshot starts
an empty store; Q3 the refusal order is documented; Q4 the full error, in the right
layout; Q5 the projection honours the tolerance and R5.8 is fixed; Q6 no residual
owed; Q7 the smaller of the two representatives, by value, the output's sign not
promised; Q8 in-tree measurement code. Your overruling of D6 ("a batch of one-tick
deltas, not a multi-tick delta") is in the BACKLOG.

## What changed for callers in this round — decided without asking; attack them

- `MemoryStoreConfig` has a fourth field, `now_ms: fn() -> u64` (three before:
  `max_snapshots`, `max_operations_before_compact`, `auto_compact`). A struct
  literal without `..` does not compile.
- `DeltaApplyError::SnapshotNotFinite` is new; `save_snapshot` refuses a non-finite
  state with it, before any prefix question.
- `GeometricError::correction` is in GA3 basis order `[s, e1, e2, e12, e3, e13, e23,
  e123]`; it is serialized, and `e3` used to come before the bivectors. No source
  file in this repository indexes it (checked: `cliffy-tsukoshi/src`, `cliffy-wasm`,
  `examples/*/src`, the templates — only built `dist/` bundles contain the struct).
- `testRare().verified` is the estimator's verdict; `testRare` and `testImpossible`
  throw on zero samples — a `JsValue` string, "sample count must be at least 1:
  zero samples verify nothing". Both are behaviour changes on a published surface,
  in an adoption PR (D11).
- `VectorClock`'s `==` is by value; `same_ticks` names it.
- `save_snapshot` and `append_operation` replay the log since the latest snapshot on
  every call — `O(entries)` each, so `O(n²)` over a log of `n` entries between
  compactions. Not measured; not claimed otherwise.
- `rotation_distance` is at most `√2` for unit quaternions; the tolerance
  `TYPED_ROTOR_TOLERANCE` (16 ε) is unchanged.

## Policy decisions — attack these; do not assume them

**D6 — the log's contract (fifth statement; `5b67648`).** As the module docs of
`cliffy_protocols::storage` state it:

- *An operation is one tick of its source.* `to_clock` is `from_clock` with the
  source's count up by exactly one; anything else is `NotOneTick`.
- *Clocks are their ticks.* A zero entry is an absent entry, in every comparison —
  and in `==`.
- *Replay is a function of the log.* From the snapshot, each recorded operation in
  turn is skipped when the state's clock covers it, refused when the clock does not
  reach its `from_clock`, applied otherwise. One rule (`step`), used by recovery,
  by append (after the shape check) and by checkpoint verification.
- *A snapshot is a checkpoint.* On an empty store, any finite pair is the seed, and
  nothing can be appended before it. Afterwards, only a pair the store's own log
  holds at a prefix reachable from the latest snapshot. A non-finite state is
  `SnapshotNotFinite`; anything else is `SnapshotNotPrefix`. Pruning never removes
  the latest snapshot. A peer's snapshot is not a checkpoint of this store.
- *The state is not a CRDT merge.* Concurrent operations compose in log order.

Round 5 overruled round 4's D6 in part; this statement takes your overruling as
written. Overrule it again where it is wrong.

**D9 — the typed rotor (as round 5 stated it, with R5.5's distance).** The bound is on
the rotation: `rotation_distance` is `min(‖p − q‖∞, ‖p + q‖∞)`. `16 ε` is empirical,
re-measured with the corrected distance (`typed_rotor_sweep_measurements`). The
output's sign is not promised. Component-wise construction remains an upstream ask
(BACKLOG).

**D7, D8, D10 — as rounds 4–5 left them**, with R5.13 and R5.14's corrections to
D8's wording: the fidelity bound is on the rounded deviation, and the excess over
it is at most half an ulp of the bound itself — `2^-87`, `6.5e-17`, at `1e-10`;
never more than `2^-53` of a normal bound — with the pinned example at `1e-20` of
it; and the ulp counts quoted are examples, not a bound.

**D11 — the JavaScript test surface decides by the Rust estimator (new; `c28599c`).**
`testRare().verified` is what `verify_with_smt` would say for the same samples, and
zero samples is an error on both `testRare` and `testImpossible`. The alternative —
documenting a second, weaker policy — is what round 5 found (R5.18).

**D12 — `verify_invariant!` asserts that no sample violated the invariant, and no
more (new; documented, not changed).** It passes where a rare invariant's report says
`verified: false`. Its doc says so; an explicit inconclusive outcome would change the
macro's behaviour and is in the BACKLOG.

**D13 — measurement code is in the tree (new; `8d3e436`).** A number that says
*measured* names a test or a `tools/measure/` tool. The probes are verbatim review
harnesses — unformatted, unlinted, outside the workspace. Attack the placement if
you think it wrong.

**D1–D5 of round 3 — stand.** `since = "TBD"` until the release PR decides it.

## Claims under scrutiny

Verbatim from the tree at the head (the CHANGELOG and the source files), with
line numbers machine-checked (`/tmp/wsa-backup/r5/check_cites_r6.py` in the author's
backup; it strips `///`/`//!` markers and rustdoc link targets in Rust files) and then
read against the text. C5–C6 and C20–C22 quote source documents; the rest the
CHANGELOG. A claim that does not reproduce is a finding; one that contradicts what the
code prints is a P1. Four of the round-5 statements that stood where these do were
found unmeasured while this contract was written, and are corrected here first — the
fidelity excess (C3), the ulp examples (C4), the browser lane's labels (C19), and the
round-4 record (C17).

**C1.** "`RotorObservation::rotation_distance`, the smaller of the largest coefficient distances to a quaternion and to its negative, compared by its own value (review round 5, R5.5: round 4 chose by the sign of the dot product — the representative nearer in the Euclidean norm, which is not always the nearer coefficient by coefficient)" (CHANGELOG.md:134–138)

**C2.** "measured worst 2.34 ε over 67,905 observations and 2.56 ε over 1,154,377, under a corrected sampler (review round 4, R4.9: the sweep's "uniform `[-0.5, 0.5)`" draw lay on `[-1, 0.5)`). The four numbers are the same with the corrected distance, and are printed by `typed_rotor_sweep_measurements` in the tree." (CHANGELOG.md:139–143)

**C3.** "the coefficient error can exceed the bound by up to half an ulp of it: `2^-87`, `6.5e-17`, at a bound of `1e-10`, and never more than `2^-53` of a normal bound. In `(1e20, -1e-10) → (1, 1e-10)` the exact excess is `9.999999999999992e-31` — `1e-20` of the bound" (CHANGELOG.md:172–176)

**C4.** "the measurements are four ulps at `1e-11 → 1e-20`, two at `1 → 1e-6`, 107 at `1e300 → 1` (2.4e-14 relative; R3.13) and 422 at `1e300 → 1e-5` (7.1e-14) — examples from one probe set, not a bound in ulps (review round 5, R5.14, on the word "loosest")." (CHANGELOG.md:202–205)

**C5.** "Whether a state whose clock is `state_clock` reaches this delta's `from_clock`: the prerequisite half of applicability, and only that." (`cliffy-protocols/src/delta.rs`:311–313)

**C6.** "answers `DuplicateOperation` and `NotOneTick` to deltas this answers `true` for, a redelivery and a jump of two ticks among them (review round 5, R5.12)." (`cliffy-protocols/src/delta.rs`:316–318)

**C7.** "`VectorClock::same_ticks` names the by-value equality, and `==` is that equality too (review round 5, Q1: round 4 had left `Eq` on the map, and a padded snapshot was refused as another clock); `.clocks ==` compares the maps." (CHANGELOG.md:253–256)

**C8.** "one rule, shared by both replay paths and by append, which checks the delta's shape first and then replays (review round 5, R5.11)." (CHANGELOG.md:260–262)

**C9.** "`save_snapshot` takes a state and a clock only when the store's own log has them: on an empty store, any state of eight finite coefficients — the seed; afterwards a pair equal to what the log has at a prefix reachable from the latest snapshot." (CHANGELOG.md:267–271)

**C10.** "None is taken now — the store reproduces what it is given, or refuses it with `SnapshotNotPrefix`; a non-finite state with the new `SnapshotNotFinite`, where `NaN` was saved, compacted and serialized as `null`." (CHANGELOG.md:277–281)

**C11.** "Pruning never removes the latest snapshot — with `max_snapshots: 0` the seed was pruned as it was saved, and the store then refused its first append (R5.3)." (CHANGELOG.md:283–286)

**C12.** "a snapshot's timestamp is read from `MemoryStoreConfig::now_ms` — the system clock where there is one, `0` on `wasm32-unknown-unknown`, where `SystemTime::now` panics and seeding a store, the one thing it needs first, panicked with it." (CHANGELOG.md:286–290)

**C13.** "`testRare`'s `verified` is the estimator's verdict — it was `failureRate <= bound`, by which one clean sample verified any bound — and `testRare` and `testImpossible` answer an error on zero samples, where they returned a report with `verified: true` and `failureRate: NaN`." (CHANGELOG.md:335–339)

**C14.** "the correction — what to add to a point to reach the manifold — was stored with `e3` before the bivectors, so `2 e₃`'s correction came out in the `e12` slot (R5.7; `GeometricError::correction` is in GA3 basis order now); a normal scale factor still overflowed the projection, `3 e₁` onto `MAX` giving `inf` (R5.6); and the forbidden grades of a pure vector or bivector were measured by squares that underflowed — a `1e-200` scalar was distance `0` from a pure bivector, `Pass`, its "projection" unchanged (R5.8)." (CHANGELOG.md:357–365)

**C15.** "two residuals each under it and together over it now project to zero (`[8e-11, 1, 0, 8e-11]` → `[0, 1, 0, 0]`; `develop` left both); and a verdict within a rounding of the tolerance moves — on 10,000 points placed exactly at `1e-10` in forbidden grades, `649b002` against this PR flips 4,129, 3,561 from fail to pass and 568 from pass to fail (`tools/measure/manifold`)." (CHANGELOG.md:366–372)

**C16.** "its mutation check is in the tree (`tools/measure/store`: eleven of twelve mutants killed, one equivalent through the public API)." (CHANGELOG.md:431–433)

**C17.** "the store gained a seeded model test, said here to fail if any of its three rules was removed — round 5 showed that it did not (R5.10; see the next entry)." (CHANGELOG.md:399–401)

**C18.** "**403 nextest + 1 ignored + 32 doctests green on the pinned nightly AND stable (1.101.0)** (390 before the round, 313 on `develop`; the ignored one is the in-tree sweep measurement, run on demand with `--release`)" (CHANGELOG.md:446–450)

**C19.** "**wasm lane in headless Chrome and Firefox — lib 2/2, `wasm_tests` 48/48 and `wasm_store` 2/2 in each, zero rustc warnings on the wasm32 target**" (CHANGELOG.md:452–454)

**C20.** "**A snapshot is a checkpoint.** [`GeometricStore::save_snapshot`] accepts a state and a clock only when the store's own log has them: on an empty store, any state of eight finite coefficients — that is the seed, and nothing can be appended before it; afterwards, exactly a prefix of the history the store holds, the latest snapshot followed by the recorded operations." (`cliffy-protocols/src/storage.rs`:32–37)

**C21.** "So an acknowledged operation stays acknowledged, whatever snapshots are saved and wherever the log is compacted — and there is no trusted value here, the store verifies what it is given." (`cliffy-protocols/src/storage.rs`:41–44)

**C22.** "Measured by [`rotation_distance`] as it is — the smaller of the two representatives' distances, review round 5, R5.5; the round-4 distance chose by the dot product, and gave the same four numbers on these sweeps: `2.34` ε over the 67,905 observations the sweep in `projection.rs` compares — 200 random ones drawn at each magnitude `2^k`, `k = -300..=300`, each coefficient uniform in `[-0.5, 0.5) · 2^k`, those degenerate under the floor skipped; `2.56` ε over 1,154,377 with seventeen times the draws; `2.50` ε over 1,159,206 and `2.63` ε over 1,155,336 with the interval shifted to `[0.25, 1.25)` and to `[-0.75, 0.25)`." (`cliffy-protocols/src/observation.rs`:148–158)

**C23.** "the full matrix at `8d3e436` (code `c28599c`), and the gate on both toolchains again at `6ac43d1`, which since changed two tests' assertions, comments and one doc comment." (CHANGELOG.md:443–446)

## Open questions (answer; do not assume)

- **Q1** (D6, checkpoint origins). A checkpoint must be reachable from the
  *latest* snapshot. The pair of a retained older snapshot is refused with
  `SnapshotNotPrefix` once a newer snapshot exists — it is no longer a prefix of
  "latest snapshot + recorded operations" (run: seed `1`, append, checkpoint
  `2 @ {a: 1}`; the seed's pair again is `Err(SnapshotNotPrefix)`, the head's pair
  again `Ok`). Is "latest only" right, given that the log before the latest
  snapshot is gone, or should any retained snapshot be an acceptable origin?
- **Q2** (D6). `is_checkpoint` compares states with `==` on coefficients, so
  `-0.0` equals `0.0`. Acceptable, or must a checkpoint be bit-identical?
- **Q3** (D6, cost). `save_snapshot` and `append_operation` replay from the latest
  snapshot on every call — `O(entries)` each, `O(n²)` over a log of `n` entries
  between compactions. Acceptable, or must the store keep a state per prefix
  before merge?
- **Q4** (R5.4). On `wasm32-unknown-unknown` the default snapshot timestamp is `0`.
  Should `Snapshot::timestamp` be `Option<u64>` — a breaking change to a serialized
  field — or is a configurable `now_ms` with a documented `0` the right stop?
- **Q5** (D11). `testRare().verified` follows the estimator and zero samples throw:
  two behaviour changes on a published JavaScript surface, inside an adoption PR.
  Right here, or split out, with the weaker rule documented until then?
- **Q6** (D12). `verify_invariant!` asserts non-violation only, and says so.
  Confirm, or is an explicit inconclusive outcome owed now?
- **Q7** (D13). `tools/measure/` keeps review probes verbatim — unformatted,
  unlinted, outside the workspace — with recorded outputs. Right home, or should
  they be `#[ignore]`d tests, or dropped with the commands kept in the contract?
- **Q8** (R5.10, method). The model asserts a minimum count per kind, and no
  refusals for ordinary steps and checkpoints. What else should it assert so that
  a mutant unobservable through the public API (`tick-preflight`) does not
  survive unlabelled — or is labelling it equivalent the honest end?
- **Q9** (R5.7, follow-on). `GeometricError::correction` is serialized in GA3
  basis order; nothing in this repository indexes it. Is the disclosure enough,
  or does the serialized array want a version marker?

## The author's own record for this round

Stated so the round can weigh it, not to pre-empt it.

- **R5.10 and R5.1 are one failure.** The round-4 model ticked its clock with
  `merge`, which keeps the larger count, so most of its "ordinary" appends were
  jumps the store rightly refused — and the test only checked that each refusal was
  *some* error. Inside the same test the author saw a state go backwards after a
  compaction and a snapshot, and changed the model to expect it. The test was said
  to be mutation-checked; the mutants it was said to detect survived it.
- **Caught by the author's own checks before landing, this round**: the first
  `rotation_distance` property test asserted a bound of `1`; the true bound is `√2`
  and the test failed on correct code. A JavaScript pin copied your number,
  `1e-10`, for the boundary witness; run, it measured `9.999999999999998e-11` — a
  copied number where a measured one was due, the failure mode of rounds 3–4. The
  first magnitude-overflow test used the naive norm in its own oracle. The first
  mutation run built the committed head instead of the working files (void, redone).
  A `RECORDED.md` row described the sampler from memory (removed). And the claim
  that the sweep's numbers did not move with the corrected distance was checked by
  running the sweep twice, not inferred.
- **Re-reading the round-5 commits found five more statements of the author's
  that no run backed**, all corrected where they stood before this contract:
  the fidelity excess ("`5e-17`", and "`1e-20` of the bound when the deviation
  is `1e-30`" — it is what the pinned example shows, not what that deviation
  gives); "the loosest accepted case" alive in two test comments after the
  documents dropped it; "422 ulps" written in three places and asserted in
  none; the browser lane's labels swapped in the evidence bullet and a commit
  message; and the round-4 record still saying, in the present tense, that the
  model test fails if any rule is removed. Each is fixed and, where a number
  was due, pinned. `develop`'s 313 was re-measured in its own target directory.
- **A build hazard, found while counting tests**: two checkouts of this
  workspace built into one `CARGO_TARGET_DIR` share artifacts — the metadata
  hash does not include the path — and the checkout whose files are older than
  the last build in the other runs that other's code without rebuilding. `cargo
  nextest list` in a clone of `649b002` printed this PR's round-5 tests. The
  recorded "before" outputs were then checked by content (each shows the
  pre-fix behaviour; the differential's sides cannot share artifacts —
  different amari versions; the mutants are cloned fresh; `near.mjs` reports
  non-zero differences, which a reused build could not). One target directory
  per checkout from here; the gate pins its own; the README says so.
- **The sibling sweep behind this contract**: the author looked for R5.8's class —
  a decision reading a norm that under- or overflows — across the workspace.
  amari 0.25's `coefficient_norm` is already scaled, so the magnitude distance, the
  error distance, the JavaScript magnitude assertions and the compressed
  transform's norms are sound. The hand-rolled squares are in samplers that draw in
  `[-1, 1)`, in `QuaternionNorm` (documented naive by design, pinned by the
  fixtures), and in rotor bivector magnitudes of components at most `1`. For R5.7's
  class — a layout crossing to JavaScript — no source file indexes `correction`.
  The author expected to find siblings and found none; that is a negative result
  from reading, not from probes.
- **What was not done**: tsukoshi's `MemoryStore`; A6's repair; the conditional
  estimator; the residual-aware fidelity comparison; the audit of callers outside
  this workspace; a checkpoint origin older than the latest snapshot (Q1); a range
  beyond the four browser tests for the `wasm32` clock.
- **The author's numbers are from code HEAD `c28599c`**; `8d3e436`, `bacf223`,
  `efc5460` and `6ac43d1` change documents, two tests in `delta.rs`, and add
  `tools/measure/`.

## Verification you should run (and retain output for)

Run all of it at the head and retain the output. The author's, for comparison:

| Gate | `nightly-2026-08-14` | stable `1.101.0` | Run at |
|---|---|---|---|
| `cargo fmt --all --check` | clean | — | `6ac43d1` |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | 0 warnings | 0 warnings | `6ac43d1` |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --all-features` | 0 | 0 | `6ac43d1` |
| `cargo nextest run --workspace` | 403 passed, 1 skipped | 403 passed, 1 skipped | `6ac43d1` |
| `cargo test --doc --workspace` | 32 passed | 32 passed | `6ac43d1` |
| `cargo test -p cliffy-wasm --target wasm32-unknown-unknown --no-run` | 0 rustc warnings | — | `8d3e436` |
| `wasm-pack test --headless --chrome` (Nix shell) | lib 2/2, `wasm_store` 2/2, `wasm_tests` 48/48, exit 0 | — | `8d3e436` |
| `wasm-pack test --headless --firefox` (Nix shell) | lib 2/2, `wasm_store` 2/2, `wasm_tests` 48/48, exit 0 | — | `8d3e436` |
| `npm run build` (wasm-pack + post-build; `html.ts` in `pkg`) | exit 0 | — | `8d3e436` |
| `cliffy-tsukoshi`: typecheck, build, vitest | 0, 0, 174 passed (6 files) | — | `8d3e436` |
| `examples`: typecheck, `build:all` | 0, 0 — 13 vite builds | — | `8d3e436` |
| `tools/create-cliffy`: build | exit 0 | — | `8d3e436` |
| fixtures | `observation-set-parity.json` md5 `680b14bd…`, `ts-emitted-wire.json` `5f224136…`, unchanged by the run | — | `8d3e436` |

`8d3e436` to the head changes `delta.rs`'s documents, two tests' assertions and
comments, the CHANGELOG, the BACKLOG and this file. `develop` at `9cc98eb`, built
in its own target directory: 313 passed, 0 skipped.

## Dispositions to re-derive (the round's weight is in the first two)

1. The store's contract, whole (D6) — your sequences, your model, the mutants.
2. What this round's fixes newly made true.
3. D9, D11, D12, D13.
4. The claims, one by one, against the tree.
5. The questions.
