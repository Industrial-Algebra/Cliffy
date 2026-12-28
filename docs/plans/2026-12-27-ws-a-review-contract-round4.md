# Review Contract — PR #366 Round 4 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract. Library code
  was last touched by `355e1ce` (rustdoc, and one behaviour-identical refactor:
  `is_applicable_to` calls `VectorClock::at_or_before`); test code by `088e939`;
  `5c9928a` and the contract commit change CHANGELOG / this file only. Cumulative
  diff: `git diff 9cc98eb...HEAD`; this round's: `git diff 281de6d...HEAD`.
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim) and the ambiguity footer. Post BEFORE triage.
- **Round**: 4 of a **breaker of 12** (operator value 2026-10-13). Convergence = a round
  with zero P1/P2.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup.
- **Your clone and evidence**: `/tmp/review-wsa-r4/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r4/evidence/`. Never write inside `/home/lucien/working/…` or
  `/tmp/ws-a-probe` (the author's checkouts), never push, never modify the PR branch.
  Retain every probe (source, command, environment, original output) under the
  evidence directory. From a local clone, `gh` needs `GH_REPO=Industrial-Algebra/Cliffy`.
  Round 3's harness is at `/tmp/review-wsa-r3/evidence/` (`replay.sh`, one mode per
  invocation); its head side resolves to `../repo`, so a copy of the scripts beside
  your clone replays every round-3 number against this head. **Browser lane on this
  host:** wasm-pack's downloaded `chromedriver`/`geckodriver` do not start (NixOS);
  run `nix shell nixpkgs#chromium nixpkgs#chromedriver -c wasm-pack test --headless
  --chrome` and `nix shell nixpkgs#firefox nixpkgs#geckodriver -c wasm-pack test
  --headless --firefox` from `cliffy-wasm/`.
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
  <https://github.com/Industrial-Algebra/Cliffy/pull/366#issuecomment-8132971180>.
  The 21 round-3 dispositions are replies on their inline threads (IDs
  `5068797879` … `5068800780`), each opening with the reviewer pair that produced
  the round.
- **Context**: the authoring session is the PR's author and has a stake in the PR
  being right. **Its triage of round 3 is not evidence.** Round 3 found six P1s, four
  of them in fixes round 2 had asked for. The value of this round is (a) in
  re-deriving a sample of the 21 dispositions yourself, (b) in attacking the **policy
  decisions** below — five are new or changed this round — and (c) in checking that
  the author's corrections of their own record are complete: four of the author's
  claims fell in round 3, and the author found two more defects of the same family
  while fixing one of them.

## What happened since round 3 (`281de6d`)

Round 3 returned **6 P1, 10 P2, 5 P3** — not converged. All 21 were replayed with
the reviewer's harness in a fresh clone of `281de6d` before any fix; every replay
reproduced. Eight commits, in order:

| commit | findings | what it does |
|---|---|---|
| `cd80d38` | R3.1, R3.2 | Each coefficient of the rescaled point is divided by the largest (the round-2 fallback multiplied by `1/largest`, `inf` for a subnormal largest); the distance reductions keep NaN; `verify` fails a NaN point with distance `INFINITY`. Both surfaces, and a manifold test in the browser-run suite, which had none. |
| `3b9b650` | R3.3, R3.4, R3.21, two siblings | One replay rule: the clock of the state an operation is applied to. Covered operations skipped, missing prerequisites refused (`MissingPrerequisite`), duplicates refused at append (`DuplicateOperation`), unclocked operations applied. `operations_since` and `recover_state` follow it. |
| `b14a2aa` | R3.5, R3.10, R3.11, R3.12, R3.13 | The fidelity tolerance is exact; `between` applies the round-1 rule (closest among eligible, additive on ties); a compressed transform must be a scalar; the size and ulp wording replaced by measurements. |
| `23b0563` | R3.6, R3.7 | `to_amari_rotor`: the identity only for an exactly absent axis; the consensus's canonical hemisphere; `TYPED_ROTOR_TOLERANCE = 16 ε`, measured. |
| `a7b5072` | R3.17 | `since = "TBD"`; both item-local allows dropped. |
| `088e939` | R3.16, R3.20 | Which interval decides a rare invariant's verdict; what the report's other two numbers are; skipped samples, stated and pinned. |
| `355e1ce` | R3.8, R3.9, R3.12–R3.15, R3.18, R3.19 | CHANGELOG, BACKLOG, the wasm `observeRotor` rustdoc, "computed norm" in both runtimes; the differential re-measured with the exact harness. |
| `5c9928a` | — | The adoption-evidence numbers at `355e1ce`. |

## Dispositions of round 3 (all 21; each is also a reply on its thread)

| id | sev | disposition | commit | test / evidence |
|---|---|---|---|---|
| R3.1 | P1 | fixed | `cd80d38` | `subnormal_points_project_and_non_finite_points_are_off_the_manifold` (`cliffy-test/src/manifold.rs`), `subnormal_projection_is_finite_and_non_finite_points_fail` (`cliffy-wasm/src/test.rs`), `test_manifold_subnormal_projection_and_non_finite_points` (`cliffy-wasm/tests/wasm_tests.rs`, browser-run) |
| R3.2 | P1 | fixed | `cd80d38` | same tests: `distance` NaN, `contains` false, `verify` fails with `INFINITY` |
| R3.3 | P1 | fixed, **policy** (D6) | `3b9b650` | `concurrent_operations_are_recovered` (thresholds 1, 2, 10; two and three nodes), `a_concurrent_operation_on_a_snapshot_holding_the_other_is_recovered` |
| R3.4 | P1 | fixed, **policy** (D6; breaking: new variant) | `3b9b650` | `an_operation_whose_prerequisite_is_missing_is_refused` |
| R3.5 | P1 | fixed, **the pair resolves to `Compressed`** (D8) | `b14a2aa` | `tolerance_is_not_rounded_up`, `a_subnormal_target_is_not_admitted_a_quantum_off` |
| R3.6 | P1 | fixed, **policy** (D9) | `23b0563` | `small_rotations_are_preserved_to_the_smallest_subnormal` |
| R3.7 | P2 | fixed, **policy** (D9) | `23b0563` | `typed_rotor_reproduces_the_consensus_within_the_bound`, `typed_rotor_sweep_stays_within_the_bound` |
| R3.8 | P2 | verified — the author's oracle was wrong; re-measured with yours | `355e1ce` | CHANGELOG:28, CHANGELOG:32; your `replay.sh diff` against this head gives 12/6/126 |
| R3.9 | P2 | verified | `355e1ce` | CHANGELOG:52 |
| R3.10 | P2 | fixed, **the round-1 operator rule restored** (D7) | `b14a2aa` | `between_picks_the_more_faithful_encoding` (reference rewritten), `between_selections` |
| R3.11 | P2 | fixed (breaking: a hand-built delta that applied is refused) | `b14a2aa` | `compressed_delta_with_a_non_scalar_transform_is_refused` |
| R3.12 | P2 | fixed (docs) | `b14a2aa`, `355e1ce` | CHANGELOG:169 |
| R3.13 | P2 | fixed (docs) | `b14a2aa`, `355e1ce` | `delta.rs`, `DeltaEncoding::Compressed` |
| R3.14 | P2 | fixed (docs) | `355e1ce` | CHANGELOG:286–288 |
| R3.15 | P2 | fixed (docs) | `355e1ce` | `cliffy-wasm/src/protocols.rs`, `observe_rotor` |
| R3.16 | P2 | fixed (docs + tests) | `088e939` | `rare_report_reproduces_its_verdict_by_the_stated_rule` |
| R3.17 | P3 | fixed — the author's rationale was false | `a7b5072` | both clippy lanes |
| R3.18 | P3 | fixed (docs) | `355e1ce` | CHANGELOG:92 |
| R3.19 | P3 | fixed (docs, both runtimes) | `355e1ce` | CHANGELOG:114; `observation.rs`, `observation.ts` |
| R3.20 | P3 | **documented and pinned, not changed** (D10) | `088e939` | `rare_skipped_samples_are_not_failures`; BACKLOG |
| R3.21 | P3 | fixed (docs), and the causal case is now an error | `3b9b650` | `a_replaced_snapshot_that_removes_a_prerequisite_makes_the_log_fail_to_replay` |

## Policy decisions — attack these; do not assume them

**D6 — one replay rule: the clock of the state an operation is applied to.** It starts
at the snapshot's and advances to each applied operation's `to_clock`. An operation
that clock *covers* — it has every tick of `to_clock` — is skipped; one whose
`from_clock` the clock does not reach is refused with the new
`DeltaApplyError::MissingPrerequisite`; any other is applied. Three consequences
the round should test, not accept:

- *Coverage is non-strict.* The round-2 rule replayed an operation only when the
  snapshot's clock was strictly before its `to_clock`; concurrent operations are
  never before one another, so compaction cleared them as covered (R3.3).
- *An operation without a clock is never covered, so it is applied.* Under either
  order the empty clock is covered by every clock, so such an operation was recorded
  and never applied — found by probe, not filed. Is "unclocked means always apply"
  right, or should `append_operation` refuse a delta that did not tick?
- *An operation the clock already covers is refused at append with the new
  `DeltaApplyError::DuplicateOperation`.* It used to be applied twice before a
  compaction and ignored after one. The alternative — record it and let replay skip
  it — is silent where this is loud. A peer redelivering under at-least-once now gets
  an error instead of a no-op. Which does the sync layer want?

**D7 — `between` applies the round-1 operator rule: of the encodings that reconstruct
the target within tolerance, the closer one; additive on a tie.** Round 2 wrote
"additive first when within tolerance" into the code and its rustdoc while two
round-1 tests still stated the operator's rule; the reviewer's `1.0 -> 1e-6` split
them (additive 135,795 ulps off and within tolerance; compressed two). This departs
from round 2's text, on purpose. The first test's reference still carried round 2's
superseded absolute floor and a ratio; it applies the documented rule to both
candidates now.

**D8 — the fidelity test is exact, and so only ever refuses more.** `deviation <=
tolerance * scale` was decided on the rounded product; that product is the
representable number nearest the exact bound, so a deviation above the bound can sit
at or below it — never the reverse. Exact comparison (`within_tolerance`: mantissa
and exponent, the 106-bit product, a 127-bit aligned comparison). The reviewer's
subnormal pair is **`Compressed`**, reconstructing the target bit-exactly: your
`log-alternative` and production agree on the bits, and your condition — refused
unless another encoding reconstructs within tolerance — resolves to it. At ordinary
scales the rounded bound also admitted one-bit excursions (`7.000000000000001e-10`
against `1e-10 * 7.0`); the exact test refuses them.

**D9 — `to_amari_rotor`: an axis is present or absent; the representative is the
consensus's; the bound is measured.** The identity is returned only for
`axis_norm == 0.0` (R3.6: `(1, 5e-13, 0, 0)` used to come back the identity; amari
carries it exactly, down to `5e-324`). The result is canonical — non-negative
scalar, and on a zero scalar a non-negative axis sum — through `RotorObservation::
canonical`, which the consensus calls too; for a negative-scalar observation that
flips every sign against `develop` and against round 2 (the same rotation).
`TYPED_ROTOR_TOLERANCE = 16 ε`: about eight rounded steps in the conversion, worst
measured 2.4 ε over 68,091 observations in the committed sweep and 2.5 ε over one
seventeen times larger. "One ulp" is gone from every document.

**D10 — a `Skipped` sample is a non-failure; the probability is unconditional over
attempts.** Stated on `verify_with_smt`, with the cost named (185 skips verify a
bound of 0.1), and pinned. The reviewer left the choice; the author took the one
that changes no number. An estimator conditional on the skip's precondition is a
different estimator and is in BACKLOG.

**D1–D5 of round 3 — confirmed by the round, with two corrections to the contract
that stated them.** D1: round 3's contract said `(1, MAX, MAX, 0)` "is the identity".
It is a 180° turn about `(1, 1, 0)`: its unit form is `(≈0, 0.707, 0.707, 0)`. The
code and the round-2 disposition were right; the sentence was wrong. D1's "true norm"
is now "computed norm" everywhere (R3.19). D5: the contract's reason — that `TBD`
fails `deprecated_semver` — was never run and is false; `since = "TBD"` is on the
deprecation and both allows are gone. D2 (one dead zone, as policy), D3 (`Verified`
only), D4 (refuse unseeded writes) stand as the round left them.

## Claims under scrutiny (verbatim from the CHANGELOG at HEAD; line numbers machine-checked at the contract commit)

### The differential, re-measured with the exact harness (R3.8, R3.9)

**C1.** "`Rotor::from_axis_angle`: 0/36 probe rotors changed." (CHANGELOG:25)
**C2.** "12 coefficients more accurate, 6 less (worst 1.7e-15 relative), 126 equal."
(CHANGELOG:28–29)
**C3.** "`RotorObservation::to_amari_rotor`: 29/36 rotors (74 coefficients) differ."
(CHANGELOG:32) — "14 at angle 5.7 that are the other hemisphere — every sign flipped,
the magnitudes bit-identical" (CHANGELOG:38–39); "50 closer, 70 equal, 24 farther —
the 14 flipped among the farther, and the other 10 within 2.7e-16 relative."
(CHANGELOG:41–43)
**C4.** "`1..=45`: 29,175 differ — 29,053 by one ulp, 122 by two, none more
(`0..=44`: 28,812 — 28,680 and 132" (CHANGELOG:52–53)

### Deltas and storage

**C5.** "a test made exactly on the three numbers, never on the rounded product"
(CHANGELOG:151–152) — and that the exact test only ever refuses more.
**C6.** "`1 → 1e-6` takes the compressed form, two ulps off, over an additive form
135,795 ulps off that is within tolerance" (CHANGELOG:153–155).
**C7.** "in JSON `Compressed` is two bytes longer than `Additive` for the same
transform, 216 against 214" (CHANGELOG:168–169).
**C8.** "four ulps at `1e-11 → 1e-20`, two at `1 → 1e-6`, 107 at `1e300 → 1`
(2.4e-14 relative" (CHANGELOG:172–173).
**C9.** "two `+1` from one base, compaction at one operation: state `2` for a log
that says `3`" (CHANGELOG:203–205) — on `develop` at `9cc98eb`.
**C10.** "An operation the clock already covers is refused at append with the new
`DeltaApplyError::DuplicateOperation` (it used to be applied twice before a
compaction and ignored after one)." (CHANGELOG:206–208) — the "used to" is at
`281de6d`; is it also true on `develop`?
**C11.** "tsukoshi's `MemoryStore` is a separate implementation and shares none of
this" (CHANGELOG:211–212).

### Rotors, both runtimes

**C12.** "worst 2.4 ε over 68,091 observations" (CHANGELOG:130) — and
"`TYPED_ROTOR_TOLERANCE` (16 ε)" (CHANGELOG:127).
**C13.** "(1, 5e-13, 0, 0)` is `1e-12` radians about `e1`, down to the smallest
subnormal" (CHANGELOG:132–133).
**C14.** "the floor is on the norm as binary64 computes it, so an observation whose
true norm is just under it is accepted when the rounded norm is not"
(CHANGELOG:114–116).

### Statistics, lint, lane

**C15.** "`p̂ + sqrt(ln(40)/(2n)) <= bound`" (CHANGELOG:235) — and that the report's
interval is Wilson's and its confidence the gap's tail.
**C16.** "`TBD` passes both clippy lanes" (CHANGELOG:58–59).
**C17.** "**375 nextest + 32 doctests green on the pinned nightly AND stable
(1.101.0)**" … "lib 2/2 and integration 45/45 in each" (CHANGELOG:265–270).

## Open questions (answer; do not assume)

- **Q1** (D6). Should an operation the log already covers be refused
  (`DuplicateOperation`), or recorded and skipped at replay? And should an operation
  with an empty `to_clock` be applied (as now) or refused?
- **Q2** (D7). Round 1's operator decision — closer reconstruction, additive on ties
  — or round 2's "additive first when within tolerance"? The code now applies the
  first and the documents say so.
- **Q3** (D8). The exact tolerance resolves the reviewer's subnormal pair to
  `Compressed`. Is there a pair it refuses that the rounded test accepted and should
  have kept?
- **Q4** (D9). Is canonicalizing `to_amari_rotor` to the consensus's hemisphere
  right, given it changes the representative for negative-scalar observations
  against `develop` and round 2? And is a bound of 16 ε, justified by eight rounded
  steps and a 2.4 ε measured worst, defensible, or should the constant be tighter?
- **Q5** (D10). Keep the unconditional estimate, or is the conditional estimator
  owed before merge?
- **Q6** (D1–D5). Round 3's confirmations stand; is `since = "TBD"` acceptable in a
  published rustdoc ("Deprecated since TBD") until a release number exists?
- **Q7** (R3.3 sibling). tsukoshi's `MemoryStore` caches, replays strictly, and does
  not validate appends. Does #366 merge ahead of its repair, as it does ahead of
  the tsukoshi delta mirror?
- **Q8** (round 2, carried). A6's repair (`Rotor::angle` via `atan2`) stays out of
  this PR by the agreed scope. Confirm or overrule.

## The author's own record for this round

Stated so the round can weigh it, not to pre-empt it.

- **Four of the author's claims fell, each corrected where it stood.** The
  differential's tally ranked shortest decimal text (R3.8); the integer grid was
  `1..=45`, not `0..=44` (R3.9); "`TBD` fails `deprecated_semver`" was asserted from
  the lint's description and never run (R3.17); "at most one ulp" for the typed rotor
  was false (R3.7). The pattern — a claim stated as measured that was not measured —
  is the same in all four.
- **Four of the six P1s were in round 2's own fixes**: the subnormal NaNs (a
  reciprocal overflow, in the fix for round 2's overflow), the NaN-masking
  reduction (in the same function), the rounded tolerance (in round 2's tolerance),
  and the axis cutoff (in round 2's `atan2` conversion).
- **Two siblings of R3.3 and one divergence were found by probe, not by review**:
  unclocked operations never applied; covered operations applied twice before a
  compaction; tsukoshi's store sharing none of the Rust semantics. All are recorded;
  none was silently folded in.
- **A misread during triage, resolved by bits.** For R3.5 the author first took the
  expected outcome (`Refused`) from the probe's printed `log-alternative`, having
  read the `got` value's digits as its own; the production path's bits showed the
  compressed form reconstructs the pair exactly. The disposition rests on the bits
  (`…f201` on both sides), not on the strings.
- **The browser lane's first run failed for an environment reason** — wasm-pack's
  downloaded driver does not start on this host — and was re-run with Nix-provided
  drivers. Both runs' facts are in this contract's header; only the second's
  numbers are claimed.
- **What was not done**: the conditional estimator (R3.20); tsukoshi's store; A6's
  repair; `verify_with_smt` keeps its name.

## Verification you should run (and retain output for)

At the head SHA, on the pinned `nightly-2026-08-14` and on `RUSTUP_TOOLCHAIN=stable`
(1.101.0). The author's numbers are from code HEAD `355e1ce`.

| gate | command | author's result |
|---|---|---|
| fmt | `cargo +nightly-2026-08-14 fmt --all --check` | clean |
| clippy | `cargo clippy --workspace --all-targets --all-features -- -D warnings` (each toolchain) | exit 0, 0, both lanes |
| rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --all-features` (each) | exit 0, 0 |
| tests | `cargo nextest run --workspace` (each) | 375 passed, 0 failed, 0 skipped — both |
| doctests | `cargo test --doc --workspace` (each) | 32 passed — both |
| wasm32 warnings | `cargo test -p cliffy-wasm --target wasm32-unknown-unknown --no-run` | 0 rustc warnings |
| wasm lane | see the header (Nix-provided drivers), `--chrome` and `--firefox` | lib 2/2, integration 45/45 — each |
| tsukoshi | `npm run typecheck && npm run build && npx vitest run` | 174 passed |
| examples | `npm run typecheck && npm run build:all` | 13 builds |
| fixtures | `md5sum test-vectors/*.json` | `680b14bd…`, `5f224136…` |

## Dispositions to re-derive (pick at least four; the round's weight is here)

1. **R3.3 / D6** — replay `store 1 concurrent=true` and `missing applicability`
   from round 3's `extra.rs` against this head; then attack the two new refusals:
   append an operation twice, and append one with an empty `to_clock`.
2. **R3.5 / D8** — `between(f64::from_bits(1 << 54), f64::from_bits(5_000_000_001))`
   in bits, both candidates; and search for a pair the exact test refuses that the
   rounded one admitted.
3. **R3.10 / D7** — `between(1.0, 1e-6)`: which encoding, how many ulps; and whether
   the rewritten reference in `between_picks_the_more_faithful_encoding` is
   independent enough of `between` to catch a regression.
4. **R3.6, R3.7 / D9** — `(1, 5e-13, 0, 0)`, `(-1, 1, 0, 0)`, `(0, -1, 0, 0)`,
   `(1, 2, 3, 1)` through `to_amari_rotor` and the consensus; the sweep's worst on a
   sample larger than the committed one.
5. **R3.8** — `replay.sh diff` with the head at this commit: are 12/6/126 and the
   29/36 breakdown reproduced; are the 14 flipped coefficients bit-identical up to
   sign.
6. **R3.1, R3.2** — the minimum subnormal and an explicit NaN through both public
   surfaces, including the built JS.
