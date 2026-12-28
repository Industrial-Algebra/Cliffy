# Review Contract — PR #366 Round 5 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract. Library code
  was last touched by `4c05ff6`; `f96de90` and the contract commit change the
  CHANGELOG, the BACKLOG and this file only. Cumulative diff: `git diff 9cc98eb...HEAD`;
  this round's: `git diff 649b002...HEAD` — five commits: `13bca96` (the store),
  `406dff4` (the manifold surfaces), `e329672` (the typed rotor), `4c05ff6` (delta and
  statistics documents, pinned), `f96de90` (CHANGELOG, BACKLOG).
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim), your position on each policy decision, your answers to the
  open questions, and the ambiguity footer. Post BEFORE triage.
- **Round**: 5 of a **breaker of 12** (operator value 2026-10-13). Convergence = a
  round with zero P1/P2.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup.
- **Your clone and evidence**: `/tmp/review-wsa-r5/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r5/evidence/`. Never write inside `/home/lucien/working/…` or
  `/tmp/ws-a-probe` (the author's checkouts), never push, never modify the PR branch.
  Retain every probe (source, command, environment, original output) under the
  evidence directory. From a local clone, `gh` needs `GH_REPO=Industrial-Algebra/Cliffy`.
- **Browser lane on this host:** wasm-pack's downloaded `chromedriver`/`geckodriver`
  do not start (NixOS); run `nix shell nixpkgs#chromium nixpkgs#chromedriver -c
  wasm-pack test --headless --chrome` and `nix shell nixpkgs#firefox
  nixpkgs#geckodriver -c wasm-pack test --headless --firefox` from `cliffy-wasm/`.

### The harness, and what each mode needs at this head (R4.18)

Round 4's contract said a copy of the scripts would replay every round-3 number. That
was false for two of six modes, and the round rightly filed it. The evidence
directory holds your round-4 directory as you left it (`r4/`) beside the round-3
harness; **the prerequisites are these**, and nothing below is promised beyond them:

| mode | at this head | needs |
|---|---|---|
| `replay.sh diff` | runs | — |
| `replay.sh core` | runs | — |
| `replay.sh api` | runs | — |
| `replay.sh wire` | runs | built wasm package and `cliffy-tsukoshi` |
| `replay.sh edges` (round-3 file) | **fails**, exit 101 — it unwraps an append this head refuses | use `bash r4/replay.sh edges` (your adaptation); needs the built wasm package |
| `replay.sh lint` (round-3 file) | **fails**, exit 1 — it splits on an attribute this head removed | use `python3 r4/lint.py` (your adaptation) |
| `bash r4/probe.sh replay_more.rs head` | runs | — |
| `bash r4/probe.sh rot.rs head` | runs, **but measures the wrong things for R4.5 and R4.9**: it replicates the round-3 comparison (canonical representatives) and the round-3 sampler | for R4.5/R4.9 use the public `RotorObservation::rotation_distance` and the committed sweep — `cargo +nightly-2026-08-14 test -p cliffy-protocols --lib typed_rotor_sweep -- --nocapture` prints the range and the worst |
| `bash r4/probe.sh history.rs base prior head` | runs | — |
| `bash r4/probe.sh extra_check.rs base prior head` | runs | — |
| `bash r4/probe.sh new.rs head` | **fails** at its line 8 — `+1: {} → {}` is refused now and the script unwraps | `bash r4/probe.sh r4/new-triage.rs head` — **the author's** adaptation, three changes: it prints the result of that append instead of unwrapping, and unwraps `save_snapshot`'s `Result` at its two call sites. Diff it against `new.rs` before trusting it |
| `node r4/js.mjs` | runs | built wasm package |

`base` is `develop` @ `9cc98eb`, `prior` is `281de6d` (the round-2 state the old
numbers come from). Whether this table is an adequate answer to R4.18 is **Q8**.

- **Prior record (settled stays settled — a finding with a recorded disposition is
  not re-raised without new evidence: a new reproduction or a changed line):**
  round-1 summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8129981210>;
  round-2 review body
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#pullrequestreview-6523725325>;
  round-2 triage summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8131774320>;
  round-3 review body
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#pullrequestreview-6524123494>;
  round-3 triage summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8132971180>;
  round-4 review body
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#pullrequestreview-6524447526>;
  round-4 triage summary
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8134652594>.
  Each disposition is a reply on its inline thread (round-4 threads
  `5069084691` … `5069087048`), opening with the reviewer pair that produced the round.
- **Context**: the authoring session is the PR's author and has a stake in the PR
  being right. **Its triage of round 4 is not evidence.** Round 4 found seven P1s, five
  of them in round 3's own fixes, as round 3 found four in round 2's. Seven of the
  author's claims have fallen in two rounds, all of one family — stated as measured,
  not measured. The value of this round is (a) in re-deriving the store contract
  **as a whole** — not finding by finding, since finding-by-finding triage is what
  produced the last two rounds; (b) in attacking the policy decisions below, three of
  which changed again; and (c) in checking the behaviour changes listed under
  "What changed for callers", which the round-4 review did not ask for and the author
  decided.

## What happened since round 4 (`649b002`)

Round 4 returned **7 P1, 9 P2, 2 P3** — not converged. All 18 were replayed with the
reviewer's harness in a fresh clone of `649b002` before any fix; every replay
reproduced (R4.5's `9007199254740992` ε, R4.9's draw range `[-0.99999947,
0.49999674]`, R4.13's `same magnitude 2`, R4.14's three revisions, R4.15's `2.0` on
`develop`).

The store was not fixed finding by finding. Its four P1s had one root — the clock was
read as proof that an operation had been applied, without saying what an operation's
clocks must look like, while any snapshot could replace the base under pending
operations — so it got one contract, stated in the module docs and pinned three ways:
each finding on the reviewer's values; save-of-recovered-state idempotence; and
`the_log_keeps_its_invariants_under_random_use` — 300 seeded runs of 60 steps mixing
every kind of append, refusal, prefix and non-prefix snapshot and compaction, zero
entries sprinkled into the clocks, checked after each step against a model through
both replay paths. **It was mutation-checked**: with the one-tick rule, the prefix
rule, or the by-value comparison removed, it fails. The first version of that model
test could not fail on the prefix rule — its non-prefix case never fired — and the
mutation run is what showed it.

The wasm `Manifold`, a second hand copy of the Rust `Manifold`'s rules, is now a
wrapper over it. Each of its defects had to be found and fixed twice, in rounds 3 and
4 alike.

## Dispositions of round 4 (all 18; each is also a reply on its thread)

| id | sev | disposition | commit | test / evidence |
|---|---|---|---|---|
| R4.1 | P1 | fixed | `13bca96` | `zero_entries_are_absent_entries`, `zero_entries_do_not_change_what_is_covered_or_reached` |
| R4.2 | P1 | fixed, **policy** (D6) | `13bca96` | `an_operation_is_one_tick_of_its_source`; your `replay_more.rs`: both orders `15` |
| R4.3 | P1 | fixed, **round 3's sibling reversed** (D6) | `13bca96` | `an_operation_without_a_tick_is_refused`, `saving_the_recovered_state_changes_nothing` |
| R4.4 | P1 | fixed, **policy** (D6) | `13bca96` | `a_snapshot_that_does_not_cover_a_prefix_of_the_log_is_refused` |
| R4.5 | P1 | fixed, **the bound is on the rotation** (D9) | `e329672` | `typed_rotor_reproduces_the_consensus_within_the_bound`, on the raw output |
| R4.6 | P1 | fixed | `406dff4` | `a_non_finite_coefficient_is_off_every_manifold_whatever_its_constraints_read`; `test_manifold_non_finite_coefficient_and_exact_magnitude_projection` (browser) |
| R4.7 | P1 | fixed (on `develop` too) | `406dff4` | `a_magnitude_projection_is_exact_where_the_answer_is_representable` |
| R4.8 | P2 | docs narrowed, per your Q4 — **the output is not promised canonical** (D9) | `e329672` | 465 of 1,000 confirmed; the test no longer canonicalizes before looking |
| R4.9 | P2 | fixed | `e329672` | 52-bit draw; range asserted; re-measured as rotations |
| R4.10 | P2 | docs qualified + pinned (D8) | `4c05ff6` | `the_fidelity_criterion_is_on_the_rounded_deviation`; BACKLOG |
| R4.11 | P2 | docs fixed + pinned | `4c05ff6` | `additive_fidelity_is_measured_and_the_refused_examples_are_refused`, `fidelity_anchors_are_as_stated` |
| R4.12 | P2 | docs limited + pinned | `4c05ff6` | `a_built_delta_may_fail_on_another_base` |
| R4.13 | P2 | **the author's claim fell** | `f96de90` | CHANGELOG:38–46 |
| R4.14 | P2 | **the author's claim fell** | `f96de90` | CHANGELOG:255–265 |
| R4.15 | P2 | **the author's claim fell** | `f96de90` | CHANGELOG:369–380 |
| R4.16 | P2 | docs fixed + pinned | `4c05ff6` | `the_gap_confidence_is_floored_at_zero` |
| R4.17 | P3 | fixed | `406dff4`, `f96de90` | CHANGELOG:310–312 |
| R4.18 | P3 | prerequisites stated, per mode (above) — **Q8** | this contract | `r4/new-triage.rs` is the author's one adaptation |

## What changed for callers — the round did not ask for these; attack them

- **`GeometricStore::save_snapshot` returns `Result`** (was `()`). Second breaking
  signature on the trait in this PR.
- **`DeltaApplyError` gains `NotOneTick` and `SnapshotNotPrefix`.**
- **A delta with empty clocks is no longer recorded.** Round 3 made "an operation
  without a clock is applied" a stated behaviour; round 4's Q1 answer was to refuse
  it, and it is refused. No production caller in the workspace appended one — only
  the store's own tests, which modelled a sequential actor with lazy `from_clock`s
  (`{}→{n:2}`, itself a jump) and now carry chained clocks.
- **The order of refusals at append** is `NoState`, `NotOneTick`, `DuplicateOperation`,
  `MissingPrerequisite`, then the arithmetic error — **Q3**.
- **wasm `Manifold.verify` failures carry the full error** — gradient and correction
  from the Rust `verify`, where the copy reported distance and message only. Distance,
  description and verdict are as before. **Q4.**
- **`Manifold::project` stops on the manifold's tolerance on the Rust side too.** The
  Rust copy ignored a custom tolerance in projection (each constraint's `satisfied`
  had a fixed `1e-10`); the wasm copy honoured it. With the default tolerance nothing
  changes. **Q5.**
- **`VectorClock`'s derived `Eq` is structural; every comparison is by value.**
  `{a: 1, b: 0} == {a: 1}` is `false`; `same_ticks` is the by-value equality; a
  zero entry that enters through a delta stays in the replayed clock. **Q1.**

## Policy decisions — attack these; do not assume them

**D6 — the log's contract (rewritten after round 4 overruled round 3's in part).**
Four rules, stated in `cliffy-protocols/src/storage.rs`'s module docs:

- *An operation is one tick of its source.* `to_clock = from_clock` with the
  source's count up by exactly one, every other count equal (absent = 0). Anything
  else is `NotOneTick`, at append and at replay. This is the one shape under which a
  clock that covers `to_clock` certifies that *this* operation — not merely one
  claiming the same ticks — was applied. It closes three of the four P1s at once: a
  jump cannot vouch for its first tick (R4.2), an operation cannot carry another
  node's tick, and an operation without a tick can never be recognised (R4.3). Your
  round-4 answer: "refuse unclocked appends without an independent watermark",
  "validate that the replay clock already covers all claimed ticks except the
  source's one next tick" — both taken. **What it costs:** a protocol that wants to
  ship several of a node's operations as one delta cannot record it (BACKLOG: "No
  aggregate delta"). Is refusing the right default, or should a multi-tick delta be a
  distinct, explicitly named thing?
- *Clocks are their ticks.* Every comparison reads an absent entry as zero. The
  derived `Eq` was left structural — **Q1** asks whether that is a trap left armed.
- *Replay is a function of the log.* From the snapshot, each recorded operation in
  turn: skipped when covered, `MissingPrerequisite` when its `from_clock` is not
  reached, else applied. One `step` is the rule, used by `MemoryStore::replay`,
  `append_operation` and `recover_state` — your R4.4 asked for both recovery paths.
  Concurrent operations are composed **in log order**; the module docs say this is an
  operation log, not a CRDT merge. A seed-then-append sequence `[×1e-6 by A, +1 by
  B]` and `[+1 by B, ×1e-6 by A]` still give `1.000001` and `0.0000020000000000000008`
  — your `new.rs` prints both — by design: that is what the two logs say.
- *A snapshot covers a prefix of the log.* `save_snapshot` refuses when the clock
  covers an operation past one it does not cover. **The snapshot's state is whatever
  the saver says**: the rule checks the clock's shape against the log, not the
  state's value against the replay of the covered prefix. A caller can save a wrong
  state at a prefix clock and the log will faithfully replay the rest onto it.
  **Q2** asks whether `save_snapshot` should verify the value, and what a snapshot
  from a peer would then mean.

**D9 — the typed rotor (changed again; your Q4 answer taken).** The bound is on the
*rotation*: `RotorObservation::rotation_distance` is the largest coefficient-wise
distance to whichever of the other quaternion and its negative is closer.
`TYPED_ROTOR_TOLERANCE` stays 16 ε, justified by measurement only — worst 2.34 ε over
67,905, 2.56 ε over 1,154,377, 2.50 and 2.63 ε with the interval shifted — the
"about eight rounded steps" argument is gone, per the round. `to_amari_rotor`
canonicalizes its *input* (kept: "reasonable for negative scalars", same rotation as
on `develop`); its output's sign is not promised (465 of 1,000 half-turns negative).
Between representatives there is no bound and the docs say so. **Q7** asks whether
the coefficient-wise measure is the right one for a bound on a rotation.

**D7, D8, D10 — as round 4 left them, with one qualification.** D7 (closest eligible,
additive on ties): unchanged. D8 (the exact product): kept per the round; the
criterion is now stated as the *rounded* deviation compared exactly — the actual
coefficient error can exceed the bound by up to half an ulp of the deviation, pinned
on your pair — and the residual-aware comparison is in BACKLOG. **Q6** asks whether
the qualification is enough or the residual is owed. D10 (unconditional estimates):
unchanged.

**D1–D5 of round 3 — stand.** `since = "TBD"` stays until the release PR decides the
number (your Q6 answer).

## Claims under scrutiny (verbatim from the CHANGELOG at `f96de90`; line numbers machine-checked and then read)

### The differential
**C1.** "`Rotor::from_axis_angle`: 0/36 probe rotors changed." (CHANGELOG:25)
**C2.** "12 coefficients more accurate, 6 less (worst 1.7e-15 relative), 126 equal." (CHANGELOG:28–31)
**C3.** "29/36 rotors (74 coefficients) differ" (CHANGELOG:32–33); "14 at angle 5.7 … two are
[magnitudes bit-identical] and the other twelve are 1 to 12 ulps apart" (CHANGELOG:38–42);
"50 closer, 70 equal, 24 farther … the other 10 within 2.71e-16 relative (the largest
2.709e-16)" (CHANGELOG:43–46)
**C4.** "`1..=45`: 29,175 differ — 29,053 by one ulp, 122 by two, none more" (CHANGELOG:55–56)

### The store
**C5.** "Its `to_clock` is its `from_clock` with the source's count up by exactly one,
every other count equal; anything else is refused with the new
`DeltaApplyError::NotOneTick`, at append and at replay." (CHANGELOG:223–226)
**C6.** "`+3: {} → {a: 2}` arriving first hid `+5: {} → {a: 1}` as a duplicate: state
`13` where test order gives `18`" (CHANGELOG:227–229) — at `649b002`.
**C7.** "the valid B-only snapshot `2 @ {B: 1}` recovered `0.0000020000000000000008`
at the same clock" (CHANGELOG:251–254) — at `649b002`.
**C8.** "on `develop` (`9cc98eb`) the cache applied both, state `3`, though its strict
replay would not have; … state `2` for a log that says `3` (`281de6d`); round 3
repaired the rule, state `3`." (CHANGELOG:255–261)
**C9.** "A duplicate `A: 1` delivered before a compaction was applied twice by both
older revisions (`3`); after one, `3` on `develop` and `2` at `281de6d`; it is refused
now." (CHANGELOG:261–264)
**C10.** "`at_or_before` used to compare structurally for equality: a redelivery padded
with a zero entry was applied twice (`3`, and `4` after a snapshot)" (CHANGELOG:235–239)

### Deltas
**C11.** "the test is made exactly on its three binary64 numbers, never on the rounded
product — though the deviation itself is a rounded subtraction" (CHANGELOG:165–167)
**C12.** "`(1e20, -1e-10) → (1, 1e-10)` is accepted with an exact error `1e-30` past the
bound" (CHANGELOG:168–170)
**C13.** "`0.2 + (0.9 - 0.2)` is `0.8999999999999999`" (CHANGELOG:181–182)
**C14.** "`between(0, MAX)` applied to `MAX` is `Err`" (CHANGELOG:199–200)
**C15.** "On `develop` it had two paths and tagged neither … when `‖from‖ >= 1e-10` it
returned the scalar `ln(‖to‖ / ‖from‖)` … and otherwise the plain difference `to -
from`, so `0 → 2` gave `2.0` and `1e-11 → 2` gave `1.99999999999`" (CHANGELOG:370–376)

### Rotors, statistics, lane
**C16.** "measured worst 2.34 ε over 67,905 observations and 2.56 ε over 1,154,377"
(CHANGELOG:135–136) — "every sign flipped, `2.0` apart, `0.28` ε as rotations"
(CHANGELOG:140–142) — "465 of the 1,000 half-turns" (CHANGELOG:144)
**C17.** "the latter is `max(0, 1 − 2·exp(−2n(bound − p̂)²))`, floored at zero — one
clean sample against a bound of `0.1` reads `−0.96` before the floor and `0.0` in the
report" (CHANGELOG:293–295)
**C18.** "**390 nextest + 32 doctests green on the pinned nightly AND stable
(1.101.0)**" (CHANGELOG:346–347) … "integration 46/46 in each" (CHANGELOG:351)

## Open questions (answer; do not assume)

- **Q1** (D6). `VectorClock`'s derived `Eq`/`PartialEq` compare the map; every decision
  compares by value. Implement `PartialEq` by value (breaking for anything that used
  `==` on clocks — `same_ticks` would be redundant), or keep the derive and the
  documented `same_ticks`?
- **Q2** (D6). `save_snapshot` checks that the clock covers a prefix, not that the
  state is the replay of that prefix. Should it verify the value (bit for bit, from
  the previous snapshot)? What would a snapshot received from a peer then mean?
- **Q3** (D6). Refusal order at append: `NotOneTick` before `DuplicateOperation`
  before `MissingPrerequisite`. A delta that is both a duplicate and missing its
  prerequisite is answered `DuplicateOperation` — right, or should the missing
  predecessor be named first?
- **Q4** (callers). wasm `Manifold.verify` failures now carry gradient and correction
  from the Rust `verify` (the copy reported distance and message only). An acceptable
  change to the JS-visible error, or should the wrapper rebuild the thin error?
- **Q5** (callers). `Manifold::project` stops on the manifold's tolerance on the Rust
  side (it ignored a custom tolerance). Right, or was the fixed `1e-10` intentional?
- **Q6** (D8). The fidelity criterion is the rounded deviation, compared exactly; the
  actual coefficient error can exceed the bound by half an ulp of the deviation.
  Qualification enough, or is the residual-aware comparison owed before merge?
- **Q7** (D9). `rotation_distance` is sign-aligned L∞ on coefficients. Is that the
  right measure for "the same rotation to within 16 ε", or should the bound be on the
  geodesic angle (`2·acos(|dot|)`), and does 16 ε hold under it?
- **Q8** (R4.18). The harness table above states what each mode needs. Adequate, or
  should the repository itself carry the replay harness (and which parts)?

## The author's own record for this round

Stated so the round can weigh it, not to pre-empt it.

- **Three more claims fell, all the same family**: the 14 flipped magnitudes
  "bit-identical" (two are — the author had compared printed strings, not bits, after
  writing in round 3 that strings had misled them); the compaction `2` attributed to
  `develop` (it is this PR's own `281de6d` — the author had not run the history probe
  against `develop` before naming it); and the removed helper described from memory of
  the round-3 text. The round-4 contract's harness promise was also false. Seven in
  two rounds.
- **Two errors of the author's own were caught by the author's own checks before they
  landed, and are recorded rather than omitted**: a draft CHANGELOG entry described
  `develop`'s helper as a difference of logs — reading `9cc98eb`'s source showed a
  log of the ratio — and the first triage summary said round 3 had misquoted it,
  which it had not. Both corrected before commit/post.
- **The model test was wrong twice before it was right**: its first non-prefix case
  could not fire, and its "jump" merged a max instead of adding two, so it asserted
  `NotOneTick` where the store rightly said `Ok`. Both showed up as red tests on
  correct code; the mutation run is what exposed the first.
- **What was not done**: the residual-aware fidelity comparison (Q6); a by-value
  `PartialEq` on `VectorClock` (Q1); tsukoshi's store; A6's repair; `verify_with_smt`
  keeps its name; the conditional estimator (D10).
- **The author's numbers are from code HEAD `4c05ff6`** and nothing after it changes
  code.

## Verification you should run (and retain output for)

At the head SHA, on the pinned `nightly-2026-08-14` and on `RUSTUP_TOOLCHAIN=stable`
(1.101.0).

| gate | command | author's result |
|---|---|---|
| fmt | `cargo +nightly-2026-08-14 fmt --all --check` | clean |
| clippy | `cargo clippy --workspace --all-targets --all-features -- -D warnings` (each toolchain) | exit 0, 0 |
| rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --all-features` (each) | exit 0, 0 |
| tests | `cargo nextest run --workspace` (each) | 390 passed, 0 failed, 0 skipped — both |
| doctests | `cargo test --doc --workspace` (each) | 32 passed — both |
| wasm32 warnings | `cargo test -p cliffy-wasm --target wasm32-unknown-unknown --no-run` | 0 rustc warnings |
| wasm lane | the header's commands, `--chrome` and `--firefox` | lib 2/2, integration 46/46 — each |
| tsukoshi | `npm run typecheck && npm run build && npx vitest run` | 174 passed |
| examples | `npm run typecheck && npm run build:all` | 13 builds |
| fixtures | `md5sum test-vectors/*.json` | `680b14bd…`, `5f224136…` |

## Dispositions to re-derive (the round's weight is in the first two)

1. **The store as a whole (D6).** Not the four findings again: write your own random
   sequences of appends, refusals, snapshots and compactions — including ones the
   author's model does not generate (a snapshot with a *wrong state* at a prefix
   clock; a delta whose `from_clock` is an ancestor and whose tick is already used;
   compaction between every step; zero entries on the state's side) — and check the
   result against your own model. Then remove each rule and confirm your test sees
   it. The author's model passed while its prefix case was dead; assume nothing.
2. **R4.1–R4.4 on your values.** `new-triage.rs` (after diffing it against `new.rs`),
   `replay_more.rs`, `r4/replay.sh edges`: `at_or_before=true true`; the jump
   `Err(NotOneTick)` in both orders; the unclocked append refused; the non-prefix
   snapshot leaving `1.000001`.
3. **R4.5 / R4.9 (D9).** `rotation_distance` on `(1e-16, -1, 0, 0)`, `(0, 1, -1, 0)`,
   the 1,000 half-turns; the committed sweep's printed range and worst; and your own
   sampler at whatever interval you like, sign-aligned. Does 16 ε hold under the
   geodesic measure (Q7)?
4. **R4.6 / R4.7.** `node r4/js.mjs` against the package you build; a non-finite
   coefficient in a slot no constraint reads, through `Manifold` in Rust and the
   wrapper; `0.5` at `1e308`, `MAX` at `1e-8`, and a target of your own.
5. **C8 / C9 / C15.** `history.rs base prior head` and the `develop` source: are the
   before-values now right for each revision, and is the removed helper described as
   it was?
6. **Q4 / Q5.** The JS-visible error shape before and after (`649b002` against this
   head), and `Manifold::project` under a custom tolerance on both surfaces.
