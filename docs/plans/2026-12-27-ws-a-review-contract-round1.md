# Review Contract — PR #366 Round 1 (WS-A: Amari 0.25.0-Thue adoption)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch `feature/amari-thue-adoption`,
  PR **#366**. Base: `develop` @ `9cc98eb` (the merge-base). **HEAD under review: the
  tip of the branch at dispatch** — the commit that adds this contract; the source
  tree was last touched by `3d56707`. Cumulative diff: `git diff 9cc98eb...HEAD`
  (24 source/manifest files, +265/−146, plus this contract).
- **Record**: PR **#366** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 366 --json headRefOid`); the review body (`gh pr review 366
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim) and the ambiguity footer. Post BEFORE triage.
- **Round**: 1. **Breaker: 12 rounds** (operator value 2026-10-13). No prior
  dispositions exist — this is the first review this PR has had.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup. Convergence = a round
  with zero P1/P2.
- **Your clone and evidence**: `/tmp/review-wsa-r1/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsa-r1/evidence/`. Never write inside `/home/lucien/working/…` (the
  author's checkout), never push, never modify the PR branch. Retain every probe
  (source, command, environment, original output) under the evidence directory.
- **Context**: the authoring session is also the PR's author and has a stake in the
  PR being right. Its summary of the work is not evidence. The value of this round is
  in attacking the claims below — several of them are precisely the kind that read as
  true because the code compiles.

## Author's pre-round self-audit (fixed before this dispatch; recorded for a complete record)

- **A1 — `#[deprecated]` was doc prose, not an attribute.** At `efb052f`,
  `cliffy-core/src/state.rs` read `/// #[deprecated = "…"]` *inside* the doc
  comment, so `GeometricState::magnitude` was never deprecated and the PR's claim
  C2 was false. RED: an example calling `magnitude()` compiled with 0 deprecation
  warnings. Fix `3d56707` moved it to a real attribute; GREEN: 1 warning
  (`use of deprecated method cliffy_core::GeometricState::magnitude`). No internal
  caller exists (`cliffy-alive`'s `magnitude()` is another type's method). You are
  still asked to verify C2 independently — do not take this note as settled.

## Claims under scrutiny (verbatim from the PR body / CHANGELOG; line numbers at HEAD)

### Vocabulary

**C1.** "`Multivector::magnitude()` → `coefficient_norm()` everywhere (the audit's
distinction: coefficient L2 norm is signature-independent and is NOT the signed
metric quadratic form)."
Sites: `cliffy-core/src/geometric.rs:180`, `cliffy-core/src/projection.rs:233`,
`cliffy-core/src/state.rs:154`, `cliffy-core/src/transforms.rs:83,155`,
`cliffy-protocols/src/delta.rs:159-160`, `cliffy-protocols/src/observation.rs`,
`cliffy-protocols/src/projection.rs`, `cliffy-test/src/{error,generators,invariants,lib,macros,manifold}.rs`,
`cliffy-wasm/src/{lib,test}.rs`, `cliffy-loadtest/src/simulator.rs:127`,
`cliffy-alive/src/{nervous_system,physics}.rs`.
Attack: (a) is the sweep complete — any `.magnitude()` on an amari type left in any
workspace member at `--workspace --all-targets --all-features`? (b) was 0.24.1's
`Multivector::magnitude` (`amari-core-0.24.1/src/lib.rs:480`) *already* the
coefficient L2 norm — i.e. is this a pure rename — or did it compute something else
(metric norm, largest coefficient, …)? Read the 0.24.1 and 0.25.0 bodies
(`amari-core-0.25.0/src/lib.rs:626,1925,2222`) and say exactly which sites, if any,
change value. (c) 0.25.0 still has `Vector::normalize` (`lib.rs:1975`), a
`Rotor::magnitude` (`rotor.rs:211`) and a `Bivector::coefficient_norm`
(`lib.rs:2222`) — read them: is `Rotor::magnitude` something a Cliffy site
should have used instead of `coefficient_norm`, and is `Vector::normalize`'s
gate what C6 claims?

**C2.** "`GeometricState::magnitude()` kept as a `#[deprecated]` alias for one cycle
(Knopper pins cliffy-core 0.3.1)." — `cliffy-core/src/state.rs:158-164`.
Attack: verify a caller gets the warning; verify the wasm export
`cliffy-wasm/src/lib.rs:1461-1465` (`magnitude`, the JS-facing name) is deliberately
NOT deprecated and delegates to `coefficient_norm()` — is the Rust-deprecated /
JS-not split stated anywhere a JS user would read? "Knopper pins cliffy-core 0.3.1"
has no local checkout to check against — mark unverifiable unless you can evidence it.

### Policy (the removed `Multivector::normalize`)

**C3.** "`Multivector::normalize` was removed upstream (CORE-07: it divided by the
indefinite metric norm and pruned at 1e-14, scale-dependently)."
Attack at the definition site: `amari-core-0.24.1/src/lib.rs:503` (and `:963`) —
what did it divide by, what was the prune threshold, and is it gone from 0.25.0's
`Multivector`? Quote the lines.

**C4.** "`GeometricState::normalize` → `None` for exact zero, no tolerance" —
`cliffy-core/src/state.rs:309-337` (`normalize`, `normalize_mut`).
Attack: this is a behaviour change for inputs 0.24.1 pruned (norm in (0, 1e-14)):
formerly `None`, now `Some` scaled to unit. (a) Is the result finite and unit-norm
across the f64 range — probe coefficients 1e-13, 1e-160, 1e-200, 1e-300,
`f64::MIN_POSITIVE`, a denormal — or can `1.0 / norm` overflow / produce NaN/inf
depending on how `coefficient_norm` is computed (read its body at
`amari-core-0.25.0/src/lib.rs:626`)? (b) `normalize_mut` on exact zero: returns
`false` and must not notify subscribers — verify. (c) Does any doc/test state the
tolerance change as a behaviour change?

**C5.** "`Rotor::normalize` → identity for zero", with the doc claim "a rotor in
Cl(3,0,0) has positive scalar-part square, so the two coincide on the versor
manifold and this only ever leaves it for the degenerate zero" —
`cliffy-core/src/transforms.rs:148-165`.
Attack: coefficient norm and metric norm coincide only on the versor manifold. For a
non-versor reachable through the public API (e.g. scalar part 0, bivector part only;
or any non-unit rotor), what did 0.24.1 return (metric norm imaginary → pruned →
identity?) and what does HEAD return (bivector/‖B‖ = a 180° rotor)? Construct it and
report old vs new if `Rotor` can be built from an arbitrary `GA3`.

**C6.** "`reflection` → the typed `Vector::normalize` (positive-square only — the
right gate for a plane normal)" — `cliffy-core/src/transforms.rs:279-295`.
Attack: a zero normal silently reflects in the e1-plane instead of erroring. Is that
fallback pre-existing at `9cc98eb` (not a regression) and is it stated in doc or test?
Is `Vector::normalize` in 0.25.0 `Some` exactly for positive metric square — read its
definition site.

**C7.** "generators/physics → local `unit_coefficient` / `unit_or_zero` helpers
preserving the former zero-stays-zero policy" — `cliffy-test/src/generators.rs:25-39`,
`cliffy-alive/src/physics.rs:7-23`.
Attack "preserving": the former policy was `normalize().unwrap_or_else(zero)` with
0.24.1's prune at 1e-14, so an input with norm in (0, 1e-14) used to become zero and
now becomes a unit vector. Reachability: `cliffy-alive/src/physics.rs:612-620` —
`distance > 0.0 && distance < 3.0` admits `distance = 1e-15`; the spring force was
formerly 0 (zero direction) and is now `spring_constant`-sized. Is that a silent
behaviour change in exactly the class the PR says did not occur (C12)? Also
`enforce_limits` (`physics.rs:727-740`): a velocity with norm in (0, 1e-14) can no
longer trigger the limit, but can it be scaled — and does the `pub(crate)` visibility
of `unit_or_zero` match its use?

### Fallible API

**C8.** "Non-test sites unwrap with the reason stated (guards exclude the failure
modes)." — `cliffy-core/src/transforms.rs:196`
(`AmariRotor::from_bivector(…).unwrap_or_else(|_| AmariRotor::identity())`),
`cliffy-protocols/src/observation.rs:119-130`
(`Rotor::from_axis_angle(…).unwrap_or_else(|_| Rotor::identity())`).
Attack: read the 0.25.0 definition sites of `Rotor::from_bivector` and
`from_axis_angle` — exactly which inputs return `Err` (zero bivector? non-unit?
non-finite? angle range?). Then construct, through Cliffy's public API, an input that
reaches the `Err` branch. If reachable, the caller receives the **identity rotation
in place of the rotation it asked for** — a silently wrong result, which is worse
than the panic it replaced. Read the guards at `transforms.rs:185-187`
(`biv_mag < 1e-10` → identity) and `observation.rs:113-114` (`sin_half < 1e-12` →
identity) and state whether they exclude every `Err` mode.

**C9.** "`delta.rs`'s compressed path falls back to ADDITIVE application when `exp`
fails rather than silently dropping the update." — `cliffy-protocols/src/delta.rs:189-201`.
Attack: (a) in `DeltaEncoding::Additive`, is `transform` the same kind of object as
in `Compressed` (a state-space difference vs a log-space bivector)? If not,
"ADDITIVE application" of a compressed transform is a third semantics, not the
additive one. (b) Does the round trip
`apply(s, compute_delta_compressed(s, t)) == t` hold on the fallback path? If not,
a receiver ends at a state the sender never had — divergence, silently. (c) Read
the 0.25.0 `Multivector::exp` error conditions (CORE-03/04) and construct a
`(from, to)` reachable from the public API that triggers `Err`; 0.24.1's `exp` was
infallible — is this a divergence path that did not exist before? (d) If the fallback
is unsound, say what the sound options are (choose the encoding at encode time; or
surface the error) — suggested fix, one paragraph.

### amari-flynn

**C10.** "`verify_probability_bound` → `verify_violation_bound` (audit F1: the old
name hid which frame the bound referred to; Cliffy's predicate is true on failure, so
the violation frame is the intended one — semantic-preserving)." —
`cliffy-test/src/invariants.rs:215-235`.
Attack at the definition sites: `amari-flynn-0.24.1/src/backend/monte_carlo.rs:21`
vs `amari-flynn-0.25.0/src/backend/monte_carlo.rs:96` — what does each compare
(estimate vs bound, which direction, which frame)? How is the returned
`VerificationResult` consumed by Cliffy's callers and does a "pass" mean the same
thing before and after?

**C11.** "`verify_with_monte_carlo` now **requires** the hold predicate. **0.24.1
hard-coded `|| true`, which made `verify_with_smt`'s SMT cross-check vacuous.** It
now supplies the invariant's own check." — `cliffy-test/src/invariants.rs:113-125`
and `:199-208`.
Attack: (a) confirm the hard-coded predicate — the author reads
`amari-flynn-0.24.1/src/backend/smt.rs:229` as
`verifier.verify_probability_bound(|| true, *probability)` under the comment "Verify
that a trivially-true predicate meets the bound"; quote it yourself. (b) Can the
cross-check FAIL now?
Construct an `InvariantTest` whose check fails on some samples and show
`verify_with_smt` reporting it. (c) The deeper question: `export_smt()` emits an SMT
obligation — is the proposition the Monte Carlo now samples **the obligation's**
proposition, or is it a second execution of `self.check` with no relation to the SMT
text? If the latter, the cross-check is still vacuous as a check of the *obligation*
(it agrees with itself). State precisely what a pass establishes.

### The silent class

**C12.** "Result: **no bit-shift in any Cliffy-exercised path.** Cliffy's GA3-Euclidean
usage sits inside the corrected domains." and "**Parity fixtures byte-stable** under
the remediated substrate (md5 identical before/after `CLIFFY_PARITY_WRITE=1`
regeneration)".
Attack: (a) reproduce the fixture md5s at HEAD — expected
`f61c74366d2f69b7fc6ca78515906162` and `5f224136e322b0a9cefbf8e3fc5763a1`, and
byte-stability under `CLIFFY_PARITY_WRITE=1 cargo test -p cliffy-protocols --test
parity_vectors` then `git status --porcelain test-vectors/` (must be empty).
(b) The fixtures cover the wire path only. Build a **differential harness**: a
scratch crate (under your evidence dir) that depends on `cliffy-core`/`cliffy-protocols`
at `9cc98eb` and at HEAD (two git checkouts / worktrees inside your clone), feeds
both the same grid of inputs, and prints `f64::to_bits()` of outputs — rotor
round-trips, `Rotor::to_amari`, `reflection`, `GeometricState::normalize` over
magnitudes 1e-300…1e300, `compute_delta_compressed`/`apply_delta`, and the
cliffy-alive physics steps from C7. Diff the two outputs. Any differing line that
is not explained by C4/C5/C7 is a P1 against this claim.

**C13.** "**313 nextest + 32 doctests green on nightly AND stable**; clippy `-D
warnings` both lanes, fmt clean, rustdoc 0 warnings."
Reproduce on BOTH toolchains — the pinned `nightly-2026-08-14` and
`RUSTUP_TOOLCHAIN=stable`. Record the exit status of each gate as its own number.

**C14.** Scope: "The real surface was ~45 sites across every crate including the wire
path's `observation.rs`/`delta.rs` and the whole of `cliffy-alive`."
Census at HEAD: any remaining 0.24.1-only API — `.magnitude()` on amari types,
`Multivector::normalize`, infallible `.exp()`, `verify_probability_bound`,
`Vector::mv` — under `--workspace --all-targets --all-features`. Count the changed
sites in the diff and compare with "~45".

## Verification instructions

Reproduce (do not trust). Each gate is ONE call whose **exit status is the
producer's own** — log to `$G=<evidence>/gates/<name>.log`, display filtered from the
log, `echo "<name> exit=$rc"`:

1. `cargo +nightly-2026-08-14 fmt --all --check`
2. `cargo +nightly-2026-08-14 clippy --workspace --all-targets --all-features -- -D warnings`
3. `RUSTUP_TOOLCHAIN=stable cargo clippy --workspace --all-targets --all-features -- -D warnings`
4. `cargo +nightly-2026-08-14 nextest run --workspace --no-fail-fast` — expect
   `313 passed`, 0 skipped.
5. `RUSTUP_TOOLCHAIN=stable cargo nextest run --workspace --no-fail-fast`
6. `cargo +nightly-2026-08-14 test --doc --workspace` — expect 32 passed in total.
7. `cargo +nightly-2026-08-14 doc --workspace --no-deps --all-features` — 0 warnings.
8. Parity: as in C12(a).
9. Amari sources for the definition-site reads:
   `~/.cargo/registry/src/index.crates.io-*/amari-core-{0.24.1,0.25.0}/src/` and
   `amari-flynn-{0.24.1,0.25.0}/src/` (both versions are present on this machine).
10. Differential harness per C12(b): both revisions built inside YOUR clone
    (`git worktree add <evidence>/base 9cc98eb`). Reconcile a green total with what
    ran — a harness that printed nothing for a case is "could not evaluate", never a
    pass.

Trust (do not reproduce): wall-clock timings. Another review is running concurrently
on this host; timings are incidental everywhere.

Do not: run `git push` or any write against the remote; write under
`/home/lucien/working/`; fix anything — report, with a one-paragraph suggested fix.

## Output format

Findings tagged **P1 / P2 / P3** under the severity scale above, each with:
`file:line` at HEAD (or the amari source path:line for upstream-facts), an exact
reproduction (command, input, observed vs. exact expected) retained under the
evidence directory, and a suggested fix. One inline PR comment per finding at the
head SHA. Review body: findings index (severity, one line each), the **claims
verdict** for C1–C14, and the **ambiguity footer** — *ambiguities I resolved and
how* (every place you had to guess what a claim meant). Your final message carries
the full findings as well.
