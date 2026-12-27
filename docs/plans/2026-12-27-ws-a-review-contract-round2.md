# Review Contract — PR #366 Round 2 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract; the source tree
  was last touched by `e51cb3e` (code) and `33a4158` (CHANGELOG/BACKLOG text only).
  Cumulative diff: `git diff 9cc98eb...HEAD`.
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim) and the ambiguity footer. Post BEFORE triage.
- **Round**: 2 of a **breaker of 12** (operator value 2026-10-13). Convergence = a round
  with zero P1/P2.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup.
- **Your clone and evidence**: `/tmp/review-wsa-r2/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r2/evidence/`. Never write inside `/home/lucien/working/…` or
  `/tmp/ws-a-probe` (the author's checkouts), never push, never modify the PR branch.
  Retain every probe (source, command, environment, original output) under the
  evidence directory.
- **Context**: the authoring session is the PR's author and has a stake in the PR
  being right. **Its triage of round 1 is not evidence.** Ten dispositions were posted
  on the round-1 threads and a summary on the PR; each asserts a replay result and a
  fix. The value of this round is (a) in re-deriving a sample of those dispositions
  yourself, and (b) in attacking the claims below, several of which are the kind that
  read as true because the tests are green.

## What happened since round 1 (`a36cd3b`)

Round 1 (`gpt-6.3-astra`, thinking high): **not converged — 5 P1, 4 P2, 1 P3.** The
author replayed every finding at `a36cd3b` against `develop` before changing code, then
landed, in order:

| commit | content | findings |
|--------|---------|----------|
| `71dc8b7` | `cliffy_core::unit_coefficient_norm`; wired into state/rotor/reflection; alive `unit_or_zero`; spring dead zone | F1, F2, F9 |
| `38aca3a` | `StateDelta::between` (fidelity rule); fallible, non-mutating apply; store refuses inapplicable deltas; `RotorObservation::to_amari_rotor → Option` | F3, F7 |
| `7f974f6` | zero-sample contract at five entry points; rare cross-check = violation bound on the invariant's own check | F4, F6, F8 |
| `4fa8c67` | clippy 1.101.0 on the stable lane — **not a review fix** (see C10) | — |
| `8178ef6` | CHANGELOG / wasm doc claims restated | F5, F8, F10 |
| `e51cb3e` | `RotorObservation::is_degenerate` gates consensus, result normalization, wasm ingress | F7 class, author-found (A5) |
| `33a4158` | differential counts re-measured at `e51cb3e`; two more alive behaviour changes stated; near-identity rotor cliff to BACKLOG (A6) | — |

An operator decision governs F3's design: **repair, keep the encodings** (do not delete
`Compressed`/`Multiplicative`).

## Claims under scrutiny (verbatim from the PR body / CHANGELOG at HEAD; line numbers machine-checked at `33a4158`)

### Normalization

**C1.** "`cliffy_core::unit_coefficient_norm` divides by the largest-magnitude coefficient
first, then by the bounded norm (two divisions; the reciprocal left `(3,4,0)` one ulp
off)." Sites: `cliffy-core/src/geometric.rs:44`; consumers `cliffy-core/src/state.rs:324`
(`normalize`), `:334` (`normalize_mut`), `cliffy-core/src/transforms.rs:159`
(`Rotor::normalize`), `:298` (`Versor::reflection`), `cliffy-alive/src/physics.rs:35`
(`unit_or_zero`).
Attack: (a) is the result a unit vector in **coefficients** — `coefficient_norm() == 1`
to within an ulp — for every finite nonzero input, including mixed scales
(`(MAX, 5e-324, 1e-300, …)`), a largest coefficient that is **negative**, all-negative,
and inputs whose largest coefficient is subnormal (the division `c / m` where `m` is
subnormal)? (b) the second step divides by the norm of the scaled vector, which lies in
`[1, √8]` — is that norm itself computed by amari's `coefficient_norm` (scaled L2), and
can *that* under/overflow at those magnitudes? (c) `GeometricState::normalize` returns
`None` for non-finite input — is that checked **before** any arithmetic, or derived from
a NaN comparison (which would also make a legitimately non-normalizable finite input
`None`)? (d) does `normalize_mut` notify subscribers on a `None` (no change)? It should
not; verify, and verify the `bool` it returns.

**C2.** "`Versor::reflection` rescales the normal by its largest component before handing
it to amari's typed `Vector::normalize`; measured at `e51cb3e` for `2e-162`, `1e-200`,
`1e200`, `5e-324`, `f64::MAX`: every one gives exactly `(scalar 0, e1 1.0, e23 0.0)`."
Sites: `cliffy-core/src/transforms.rs:298`; test `:649`.
Attack: (a) reproduce the five values independently; (b) **oblique** normals near both
limits — e.g. `(1e-200, 1.6e-200, 0)`, `(1e300, 1.6e300, 0)`, `(5e-324, 1e-323, 0)` —
where every component is rescaled and the unit direction is irrational: is the
reflection's normal within rounding of the true one? (c) a normal whose largest
component is **negative** — rescaling preserves direction, but check the versor's
sign/orientation convention against `develop` for an ordinary negative normal;
(d) is the e1-plane fallback for a zero/non-finite normal what the doc says, and does
the test pin it (`reflection_zero_or_non_finite_normal_falls_back_to_e1`)?

**C3.** "The connection spring has an explicit dead zone, `MIN_SEPARATION = 1e-14` … The
connection spring itself is bit-identical to `develop` on all 11 probe separations
(`5e-324` … `2`)." Sites: `cliffy-alive/src/physics.rs:20` (constant), `:35`.
Attack: (a) re-run the paired probe's `spring/` bucket (`/tmp/review-wsa-r1/evidence/probe.rs`,
`physics()`): is it really 11/11 identical? (b) the dead zone is a **discontinuity** at
`1e-14` exactly (force 0 inside, finite outside): what is the force magnitude just
outside, and is a discontinuity of that size acceptable for a UI physics step — or
should the spring be continuous (e.g. linear ramp)? This is a policy question the
author chose without operator input; say whether the constant and the shape are
defensible. (c) other force terms at coincident cells — collision resolution,
alignment, damping: do any now behave differently from `develop` at separations
below `1e-14`? The probe's `force/` and `limit/` buckets say yes (see C4); look for
ones the probe does not cover.

**C4.** "The velocity limit is now enforced for tiny velocities the prune used to skip
(with `max_velocity = 5e-16`: `1e-14` used to be clamped to **zero** and `1e-15` left
unclamped; both are `5e-16` now); a `Force` whose direction vector is tiny is no longer
annihilated (`develop` gave a magnitude-1 force a zero direction)."
Attack: (a) reproduce both with the probe's `limit/` and `force/` buckets; (b) is the
`Force` change **safe** — a magnitude-1 force now acts along a direction that `develop`
silently dropped: can that produce a visible jump for a cell whose force direction was
sub-`1e-14` by accident (e.g. an uninitialised `Force` with a zero-but-not-exactly-zero
direction)? Zero itself must still give zero; verify. (c) are both changes covered by
tests, or only by the CHANGELOG sentence?

### Deltas and storage

**C5.** "`StateDelta::between` chooses the encoding while both states are in hand — the
one whose reconstruction is closer to the target, coefficient-wise, additive winning
ties. Compressed is taken only where it beats additive: the cancellation cases (`1 →
1e-20`, whose additive delta is `-1.0`)." Sites: `cliffy-protocols/src/delta.rs:156`
(`between`), `:232` (`compressed_reconstruction`), `:251` (`deviation`).
Attack: (a) the rule is ℓ∞ over the 8 coefficients with **strict** inequality — verify
by reading; (b) `compressed_reconstruction` emits a **scalar** transform
`ln(‖to‖/‖from‖)`, so `exp(T)·from` is `from` scaled to `‖to‖`: it can only beat
additive when `to` is (numerically) a scalar multiple of `from`. Find a non-scalar
pair where compressed wins — if one exists the claim "the cancellation cases" is too
narrow; if none exists, say whether a scalar-only encoding deserves to exist; (c) the
gate `from_mag < 1e-10 → additive`: a valid `from = 1e-11` with `to = 1e-20` — what is
chosen and what does applying give? Is the result acceptable or is the gate hiding a
cancellation the rule was designed for? (d) `deviation` treats a NaN deviation as
"never less" — construct a `to` with one NaN coefficient: what does `between` return and
what does `apply_delta` do? (The doc says additive/multiplicative are total and
propagate non-finite input "as before".)

**C6.** "`apply_delta` and `DeltaBatch::apply_to` return `Result` and never mutate on
failure. `GeometricStore::append_operation` refuses an inapplicable delta before
recording anything — state, log and clock unchanged." Sites: `cliffy-protocols/src/delta.rs:299`
(`apply_delta`), `:412` (`apply_to`), `:263` (`DeltaApplyError`);
`cliffy-protocols/src/storage.rs:95` (`append_operation`), `:191`
(`get_current_state`), `:361` (`recover_state`); test `:559`.
Attack: (a) read `apply_to`: is the scratch-copy commit truly all-or-nothing, including
when a **later** delta fails after earlier ones applied to the copy? (b) in
`append_operation`, the `current_state == None` branch validates with
`check_transform` only — is that sufficient? What is recorded, and what does
`get_current_state` then return after a snapshot load with no snapshot? (c) the
compaction triggered after a successful append (`should_compact`) — can it run on a
store whose state was just advanced, and is the snapshot it writes the **validated**
state? (d) the trait method `GeometricStore::append_operation` now returns `Result` —
`MemoryStore` is the only in-workspace implementor (`storage.rs:216`); confirm, and
confirm the CHANGELOG calls this out as breaking for external implementors or say so.
(e) `get_current_state` stops at the **first** failing replay and returns `Err` — is
"first error" enough to diagnose a corrupted log, and is any state exposed on the
`Err` path?

**C7.** "`RotorObservation::to_amari_rotor` returns `Option` — `None` for a non-finite
component, the zero element, an axis-less non-unit scalar, or an axis whose length is
not finite." Site: `cliffy-protocols/src/observation.rs:137`.
Attack: (a) check each of the four `None` classes against the code and the test
`non_finite_rotor_observation_has_no_rotor`; (b) the near-identity branch
(`sin_half < 1e-12 → Some(identity)`) — what observation is that? `w` near `±1`; is a
rotor observation `(|w| > 1, …)` clamped silently (`w.clamp(-1.0, 1.0)`)? Is silent
clamping of an invalid observation a fabrication of the kind F7 objected to? (c) A6
(BACKLOG): the same conversion family in `cliffy-core` has a near-identity **precision
cliff** — `Rotor::to_amari_rotor` returns the identity for rotations below ~1e-8 rad
(`cliffy-core/src/transforms.rs:185`; identical on `develop`). The author recorded it
and did **not** fix it here. Say whether that is the right call for this PR or a P1
that must block: is any production path exposed?

### Degeneracy and the wire

**C8.** "`RotorObservation::is_degenerate` (below the floor **or not finite**) gates the
consensus, the result normalization and the ingress. Ordinary inputs are bit-identical,
which the parity fixtures pin." Sites: `cliffy-protocols/src/observation.rs:103`
(`norm`), `:118` (`is_degenerate`); `cliffy-protocols/src/projection.rs:150`, `:193`;
test `:327`; `cliffy-wasm/src/protocols.rs:335` (`validate_rotor`), `:390` (native
test); the wasm-gated binding test runs in CI's `wasm-pack test` lane.
Attack: (a) **exhaustiveness** — the author found this class by grepping `.norm()`; do
the same across `--workspace --all-targets --all-features` and across
`cliffy-tsukoshi/src`: any other consumer that normalizes a rotor/vector/scalar
observation or a force without a finiteness guard? (`lattice.rs`, `crdt.rs`,
`cliffy-loadtest/src/simulator.rs`, `cliffy-wasm/src/lib.rs`.) (b) `norm()` is still the
naive `sqrt(⟨q,q⟩)`: it overflows above ~`1e154` and underflows below ~`1e-162`. The
floor makes underflow harmless (skipped as degenerate — but is a **valid** `1e-200`-scale
observation rightly skipped? The contract says "below the floor", so yes by contract;
say whether the floor itself is right). Overflow is now refused: is refusing a
representable direction (e.g. `(0, 1e200, 1e200, 0)` is a fine 180° turn) the right
policy, versus rescaling? (c) the scalar/vector paths: `scalar_mean`, `vector_mean`
(`projection.rs:62-104`) — do they guard non-finite values, or does a NaN scalar
observation poison the mean? If not, that is the same class unfixed — say so with a
line. (d) does `rotor_consensus_with_weights` count a skipped observation in any
denominator the caller can observe? (e) the wasm error strings changed
(`"non-normalizable rotor: norm is not finite"`): is any consumer (TS wrapper, docs,
examples) matching on the old string?

**C9.** "A zero sample count panics at Cliffy's boundary, documented at all five entry
points"; "`RareInvariant::verify_with_smt` cross-checks with `verify_violation_bound`
on the invariant's own check against its declared bound, in the report's single
sampling pass." Sites: `cliffy-test/src/invariants.rs:32` (`require_samples`), `:151`
(impossible `verify_with_smt`), `:251` (rare `verify_with_smt`), `:266` (`probabilistic`);
test `:494`.
Attack: (a) the **impossible** variant (`:151`) still routes through
`obligation.verify_with_monte_carlo(pred, samples)` — amari-flynn 0.25 documents that a
concentration-bound obligation's Monte Carlo check "does not sample any system
property" (`amari-flynn-0.25.0/src/backend/smt.rs:323-324`), yet round 1 observed
`Violated` for an always-failing impossible invariant. Explain that observation from the
flynn source (which obligation kind does `ImpossibleInvariant::export_smt` build?), and
say whether `:151` is sound or only accidentally right. (b) the method is named
`verify_with_smt` and no longer touches SMT on the rare path — is keeping the name a P3
or a P2 (an API that says SMT and does statistics)? (c) `verified = result == Verified
|| failure_rate < bound` (`probabilistic`): the second disjunct can verify on a small
sample where the estimator says `Inconclusive` — is that a value oracle or a
sample-size loophole? (d) with the cross-check sharing the report's pass, are the two
verdicts now **dependent** in a way the docs should call out?

### Claims, lint-only commit, and process

**C10.** "`4fa8c67` is not a review fix … behaviour-identical." Sites:
`cliffy-alive/src/ui_organism.rs:284` (and two sibling loops), `cliffy-core/benches/propagation.rs:55`.
Attack: (a) `ui_organism.rs`: the old loops iterated `0..self.dimensions`; the new
iterate `self.grid`. Find every construction and mutation of `self.grid`
(`new`, `from_snapshot`, `load`, resize…) and show whether `grid.len() == dimensions.1`
and `grid[y].len() == dimensions.0` is an invariant. If any path can make them differ,
the rewrite is **not** behaviour-identical (old: panic on index out of bounds or
silently fewer cells; new: iterate what exists) — that would be a P1 on this commit.
(b) the render loop now `flatten()`s — the order of `children` is row-major either way;
confirm. (c) the bench: `ticks` moved into the closure — confirm nothing read `ticks`
after the loop (the old code did not, or clippy would not have flagged the clone).

**C11.** The CHANGELOG's differential paragraph ("Measured at `e51cb3e` against `develop`
… `Rotor::from_axis_angle` 0/36; `Rotor::to_amari_rotor` 7/36 and
`RotorObservation::to_amari_rotor` 18/36 changed, every one by rounding …;
`GeometricState::magnitude` 11/19 changed — 2 by rounding, 9 where `develop` printed
`0.0` for norms below `1e-14`"). Site: `CHANGELOG.md:9` onward.
Attack: the author's adaptation of the round-1 probe for the HEAD API is at
`/tmp/wsa-triage-r2/probe-head.rs` (outputs `base/out`, `head/out`; the base side is
the round-1 probe unchanged). **Do not trust it.** Re-derive at least the three counts
you consider most load-bearing with your own probe, and check the classification
"rounding" — the author's first ulp-distance script mis-graded coefficients near zero
and mis-indexed the vector layout (z sits at coefficient 4, not 3); look for the same
mistakes.

**C12.** "Parity fixtures byte-stable (`f61c743…` / `5f224136…`) — with the condition
stated." Attack: confirm the md5s; then attack the **condition**: list which code paths
the fixtures exercise (`cliffy-protocols/tests/parity_vectors.rs`,
`cliffy-tsukoshi/src/protocols/parity.test.ts`) and name one path that changed in this
PR and that they do not cover. If none, say the fixtures are stronger than the CHANGELOG
gives them credit for.

## Open questions the author did not resolve (answer, do not assume)

- **Q1.** `#[deprecated(since = "0.5.0")]` (`cliffy-core/src/state.rs:159`) asserts the
  next release is 0.5.0. The workspace version is 0.4.0 and no release decision is
  recorded in this PR. Is `since` a claim this PR is entitled to make?
- **Q2.** `MIN_SEPARATION = 1e-14` reproduces the old prune threshold for the spring.
  Is "reproduce the old effective behaviour" the right criterion, or should the dead
  zone be derived from cell sizes / time step?
- **Q3.** `Compressed` and `Multiplicative` are constructed only in tests, in both Rust
  and the TS mirror; the operator chose to keep and repair them. After C5(b), say
  whether the repaired `Compressed` has a **caller** that can ever receive it from a
  wire peer other than a test.
- **Q4.** The TS mirror (`cliffy-tsukoshi/src/protocols/{delta,projection,observation}.ts`)
  carries the F3 and A5 defects; this PR does not touch TypeScript. BACKLOG entries
  exist. Should #366 merge ahead of the mirror fix, given Rust/TS parity is a stated
  contract of the protocol?
- **Q5.** A6 (near-identity cliff, BACKLOG): pre-existing on `develop`, identical at
  HEAD. Block, or follow-up?

## Verification you should run (and retain output for)

```bash
cd /tmp/review-wsa-r2/repo && git rev-parse HEAD && git status --porcelain
cargo fmt --all -- --check
cargo +nightly-2026-08-14 clippy --workspace --all-targets --all-features -- -D warnings
RUSTUP_TOOLCHAIN=stable cargo clippy --workspace --all-targets --all-features -- -D warnings   # stable is 1.101.0
cargo +nightly-2026-08-14 nextest run --workspace        # author reports 346 passed
RUSTUP_TOOLCHAIN=stable cargo nextest run --workspace    # author reports 346 passed
cargo +nightly-2026-08-14 test --workspace --doc         # author reports 32 passed
RUSTDOCFLAGS="-D warnings" cargo +nightly-2026-08-14 doc --workspace --no-deps
md5sum test-vectors/observation-set-parity.json test-vectors/ts-emitted-wire.json   # f61c74366d2f69b7fc6ca78515906162 / 5f224136e322b0a9cefbf8e3fc5763a1
```

The author's gates, both lanes, at `e51cb3e`: fmt clean; clippy 0/0; rustdoc 0;
346 nextest ×2; 32 doctests ×2; fixtures as above. CI on the PR is the independent
check — read it, do not take these numbers.

## Dispositions to re-derive (pick at least three; the round's weight is here)

- **F3** (`38aca3a`): `1e-9 → exp(710)·1e-9` compressed must now be `Err(CompressedExpFailed)`
  with the state untouched; `0 → 2` must give `2.0`; `1 → 1e-20` must choose `Compressed`
  and reconstruct to within a few ulp; `1 → 2` must choose `Additive`.
- **A5** (`e51cb3e`): `rotor_consensus([RotorObservation{0, MAX, MAX, 0}])` must be
  `None`; the same observation mixed with a good one must not change the result's bits;
  `validate_rotor(0, MAX, MAX, 0)` must be `Err`.
- **F1/F2** (`71dc8b7`): `normalize` of `(0, 5e-324, 0)` finite unit; of `(MAX, MAX, 0)`
  finite unit; reflection with normal `2e-162` exact.
- **F4/F6** (`7f974f6`): `verify(0)` panics with Cliffy's message; always-failing rare
  invariant with bound 0.1 cross-checks `Violated`.
