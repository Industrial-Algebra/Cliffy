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
    value:** 0.24.1's `magnitude` computed `sqrt(|⟨A rev(A)⟩₀|)` over a
    geometric product that skipped every coefficient below `1e-14`;
    0.25.0's `coefficient_norm` is a scaled coefficient L2. Measured with
    the reviews' differential harness — the round-3 one, which parses
    binary64 exactly — `develop` (`9cc98eb`) against #366 at the round-3
    code HEAD `355e1ce` (the round-2 figures were taken at `1324890`):
    - `Rotor::from_axis_angle`: 0/36 probe rotors changed.
    - `Rotor::to_amari_rotor`: 7/36 rotors (18 coefficients) differ from
      `develop`, all within 15 ulp. Against the exact conversion of the
      same quaternion: 12 coefficients more accurate, 6 less (worst
      1.7e-15 relative), 126 equal. (The round-2 entry said 14 and 4: the
      author's oracle parsed each number's shortest decimal text, not its
      binary value — review round 3, R3.8.)
    - `RotorObservation::to_amari_rotor`: 29/36 rotors (74 coefficients)
      differ. 10 where `develop` printed `0.0` — the prune — for a
      coefficient of about `1e-9`; 20 at angles 0.1 and `1e-6`, where
      `develop`'s `acos(w)` lost digits near `w = 1` (4.4e-5 relative at
      `1e-6`), recovered by `atan2(‖axis‖, w)`; 1 at angle π (scalar
      `-3.83e-16` → `6.12e-17`, the correctly rounded `cos(π/2)`); 29
      within 16 ulp; and 14 at angle 5.7 that are the other hemisphere:
      the same rotation in the consensus's canonical form, every sign
      flipped (round 3, R3.6 and R3.7). Their magnitudes are not all
      bit-identical — the round-3 entry said so — two are and the other
      twelve are 1 to 12 ulps apart (review round 4, R4.13). Against the
      exact conversion of each probe quaternion, coefficient for
      coefficient: 50 closer, 70 equal, 24 farther — the 14 flipped among
      the farther, and the other 10 within 2.71e-16 relative (the largest
      2.709e-16).
    - `GeometricState::magnitude` → `coefficient_norm`: 13/22 probe inputs
      differ; with both results finite, 11/19 — one by rounding
      (‖(1,2,3)‖ `3.7416573867739413` → `3.741657386773941`), one by
      partial pruning on `develop` (`(1e-14, 1e-15, 0)`: `1e-14` →
      `1.004987562112089e-14`), and nine where `develop` printed `0.0` for
      a norm it pruned entirely (`5e-324` … `1e-15`) and the true norm is
      printed now. The other two are overflow recoveries, `1e200` and
      `1e300` (`inf` → finite). Over the 91,125 integer triples in
      `1..=45`: 29,175 differ — 29,053 by one ulp, 122 by two, none more
      (`0..=44`: 28,812 — 28,680 and 132; the round-2 entry named the
      wrong domain — review round 3, R3.9).
    - The parity *fixture*'s 11 existing cases are byte-stable (their
      inputs lie where both agree); one case was added (below).
    `GeometricState::magnitude()` stays as a real `#[deprecated]` alias —
    **Rust only**, with `since = "TBD"` (the next release number is not
    decided, and `TBD` passes both clippy lanes — review round 3, R3.17);
    the wasm export keeps the JS name `magnitude()` and delegates to
    `coefficient_norm()`.
  - `Multivector::normalize()` removed upstream (CORE-07: it divided by the
    indefinite metric norm and pruned at 1e-14, scale-dependently). Each
    Cliffy site normalizes explicitly by coefficient norm, its policy
    stated, through one robust primitive —
    `cliffy_core::unit_coefficient_norm` (divide by the largest
    coefficient, then by the bounded norm). The one-step
    `mv * (1.0 / norm)` overflowed to NaN/inf for the smallest subnormals
    and collapsed `(MAX, MAX, 0)` to zero. Range safety is about the norm:
    a coefficient with no representable value on the unit element rounds
    to `0`, and the result's norm is within a few ulp of 1 (9 of the
    review's 200,000 probes above one epsilon, none above two — a test
    now). Policies: `GeometricState::normalize` (`None` for the zero
    element and for non-finite input; no tolerance), `Rotor::normalize`
    (identity), `reflection` (the normal is rescaled before amari's typed
    `Vector::normalize`, whose naive metric square lost the unit normal at
    `2e-162`; a zero or non-finite normal falls back to the e1-plane —
    pre-existing for the zero normal, new for a non-finite one, where
    `develop` returned `[NaN, 0, 0]`), physics `unit_or_zero` (zero); the
    generators keep a local helper behind their own `> 0.1` guards.
  - **`cliffy-alive`: one dead zone for every pair interaction.**
    `MIN_SEPARATION = 1e-14` is the layer's one definition of
    "coincident": cells at most that far apart exert no connection spring
    and no local force, and are not resolved by collision — exactly and
    nearly coincident alike. It used to be a side effect of the algebra's
    prune (a displacement with every component below `1e-14` had magnitude
    exactly `0` and failed every `distance > 0.0` gate); with the prune
    gone those gates passed, and cells `1e-15` apart gained a full-strength
    spring and local forces. Paired against `develop`: the spring is
    bit-identical at all 13 probe separations (the eleven of round 1,
    `0` … `1`, plus `next_up(1e-14)` and `2`), and collisions agree —
    resolving or not — at every sampled axis-aligned separation (54 of 500
    final positions differ in the last bit of the gap,
    `0.9999999999999999` against `1.0`; review round 3, R3.18). Local
    forces differ at exactly
    `1e-14` only, where the component-wise prune did not apply and this
    distance-based zone does. Both differ for diagonal displacements with
    distance in `(1e-14, √2·1e-14]` whose components are all below
    `1e-14`: `(7.1e-15, 7.1e-15)` gets no force and no collision
    resolution there — the pruned normal left the pair stuck — and both
    here. Also in `cliffy-alive`: the velocity limit
    is enforced for tiny velocities the prune used to skip (with
    `max_velocity = 5e-16`: `1e-14` used to be clamped to **zero** and
    `1e-15` left unclamped; both are `5e-16` now), and a `Force` whose
    direction vector is tiny is no longer annihilated (`develop` gave a
    magnitude-1 force a zero direction) — which cuts both ways: an
    accidental residue direction now yields a full-magnitude force where
    it used to yield none. The dead zone and the direction rule are
    compatibility policy, not physics; both are open in the BACKLOG.
  - **Rotor observations are quaternions up to scale.**
    `RotorObservation::as_unit` is the one normalization — the ordinary
    path bit for bit, over- and underflow settled by the largest
    component — and `is_degenerate` is its complement: the zero element,
    a non-finite component, or a computed norm below `1e-12` — the floor
    is on the norm as binary64 computes it, so an observation whose true
    norm is just under it is accepted when the rounded norm is not
    (`(9.999999999999998e-13, 1.66e-20, 0, 0)`; review round 3, R3.19). So
    `(0, MAX, MAX, 0)` is a 180° turn about `(1, 1, 0)`. On `develop` both
    runtimes divided by its `inf` norm and returned the **identity rotor**
    for an observation carrying that turn; round 1 of this PR refused it
    as degenerate — which discarded a real rotation, and split Rust
    (`null`) from TypeScript (identity) on accepted wire bytes. Round 2
    settles it: the consensus, its result normalization, the typed
    conversion and the wasm ingress all use `as_unit`, and
    `cliffy-tsukoshi` ports it (`rotorAsUnit`, `isDegenerateRotor`); a
    shared parity vector pins both runtimes bit for bit. The typed rotor
    is the same rotation as the consensus's unit quaternion, to within
    `TYPED_ROTOR_TOLERANCE` (16 ε) and no better (amari 0.25 has no
    component-wise rotor constructor): five ulps for `(1, 2, 3, 1)`, a
    `6.1e-17` scalar for an exact half-turn, `±0.0` signs. The bound is on
    the *rotation* — `RotorObservation::rotation_distance`, the smaller of
    the largest coefficient distances to a quaternion and to its negative,
    compared by its own value (review round 5, R5.5: round 4 chose by the
    sign of the dot product — the representative nearer in the Euclidean
    norm, which is not always the nearer coefficient by coefficient) —
    and is empirical: measured worst 2.34 ε over 67,905 observations and
    2.56 ε over 1,154,377, under a corrected sampler (review round 4,
    R4.9: the sweep's "uniform `[-0.5, 0.5)`" draw lay on `[-1, 0.5)`).
    The four numbers are the same with the corrected distance, and are
    printed by `typed_rotor_sweep_measurements` in the tree. As
    representatives there is no bound: at the hemisphere boundary the
    eigensolver rounds `(1e-16, -1, 0, 0)`'s scalar to zero and picks the
    other one — every sign flipped, `2.0` apart,
    `0.28` ε as rotations (R4.5). And the output's own sign is not
    promised: it converts from the canonical form of its observation, but
    465 of the 1,000 half-turns with integer axes `1..=10` come back with a
    negative scalar (R4.8). A present axis is a rotation at any size:
    `(1, 5e-13, 0, 0)` is `1e-12` radians about `e1`, down to the
    smallest subnormal — it used to come back the identity (review round
    3, R3.6 and R3.7).
  - Fallible rotor API: `Rotor::{from_bivector, from_axis_angle,
    to_rotation_matrix, apply_to_vector}` and `Multivector::exp()` return
    `Result`; test fixtures `.expect()`.
    `RotorObservation::to_amari_rotor` returns `Option` — `None` exactly
    for a degenerate observation, never a fabricated identity rotor (used
    by tests and conversions only; the projection path works on plain
    quaternion components). `Rotor::from_axis_angle` normalizes its plane
    robustly: the axis `(MAX, MAX, 0)` used to overflow to a rotor of norm
    `6e-17` that mapped `e3` to `3.7e-33`. `cliffy_core::Rotor::
    to_amari_rotor` guards a non-finite plane or angle explicitly and
    documents its identity fallback: `Rotor` accepts arbitrary `GA3`
    without validating rotor structure, so that fallback is a sanitize,
    not an excluded case.
  - **`delta.rs` repaired** (review rounds 1–4). `StateDelta::between`
    returns `Result`: of the encodings that reconstruct the target — every
    coefficient within `FIDELITY_TOLERANCE` (1e-10, relative to the
    target's largest coefficient; the test is made exactly on its three
    binary64 numbers, never on the rounded product — though the deviation
    itself is a rounded subtraction, so the coefficient error can exceed
    the bound by up to half an ulp of it: `2^-87`, `6.5e-17`, at a bound
    of `1e-10`, and never more than `2^-53` of a normal bound. In
    `(1e20, -1e-10) → (1, 1e-10)` the exact excess is
    `9.999999999999992e-31` — `1e-20` of the bound (review round 4,
    R4.10; round 5, R5.13, on "one part in `1e20`", an example read as a
    bound) — it chooses the one that lands closer, additive on a tie:
    `1 → 1e-6` takes the compressed form,
    two ulps off, over an additive form 135,795 ulps off that is within
    tolerance (review round 3, R3.5 and R3.10) — or refuses the pair
    (`DeltaApplyError::Unrepresentable`). Refused: a sign change the
    difference cannot carry (`1.1e308 → -8e307` reconstructed `+8e307`), a
    difference that overflows (`MAX → -MAX`, whose serialized `inf` did
    not even decode), a factor with no `f64` (`1e300 → 1e-26`), a direction
    change under cancellation (`1 → (1e-20, 5e-21, 0)`), a non-finite
    state. There is no absolute source floor (it used to choose the
    additive form for `1e-11 → 1e-20`, 210,911,779 ulp off, where the log
    form is 4 ulp off). `Additive` is measured by the same tolerance, not
    exact by construction — `0.2 + (0.9 - 0.2)` is `0.8999999999999999`
    (review round 4, R4.11). `apply_delta` and `DeltaBatch::apply_to`
    return `Result` and never mutate on failure: an additive sum that overflows,
    or a compressed factor that is not a normal `f64` — `exp(-750)` is
    `0.0` and silently rescaled `1e300` to `0.0`; `exp(710)` overflows.
    Every encoding carries one GA3 and estimates the same size; the
    serialized length depends on the codec — in JSON `Compressed` was two
    bytes longer than `Additive` for the same `+1` transform (empty source
    clock, one target tick, a nil id: 216 against 214; the totals are
    example-specific) (review round 3, R3.12). No per-component or
    bit-exact guarantee is made for the compressed form, and none in
    ulps: the guarantee is the
    relative test, and the measurements are four ulps at `1e-11 → 1e-20`,
    two at `1 → 1e-6`, 107 at `1e300 → 1` (2.4e-14 relative; R3.13) and
    422 at `1e300 → 1e-5` (7.1e-14) — examples from one probe set, not a
    bound in ulps (review round 5, R5.14, on the word "loosest"). A
    compressed transform must be a scalar — `exp` of anything else
    changes the state's grade, not its scale, and is refused (R3.11). It
    is kept for parity with tsukoshi's `DeltaEncoding`, and
    `Multiplicative` is never selected by `between`. A delta built by
    `between` never fails on the state it was computed from, and can on
    any other — `between(0, MAX)` applied to `MAX` is `Err`; a delta
    carries no source state to check against (review round 4, R4.12). The
    tsukoshi `applyDelta` is still infallible (BACKLOG).
  - **The store's log is its only source of truth** (review rounds 2–4).
    `MemoryStore` no longer caches a current state beside the log;
    `get_current_state` and `recover_state` replay snapshot + log every
    time. `append_operation` validates the delta against the replayed
    state *and clock* before recording it, and refuses with
    `DeltaApplyError::NoState` while the store holds no snapshot (an
    unseeded append used to be recorded, then vanish — or fail — at
    compaction). `compact()` snapshots the replayed state with a covering
    clock and never clears the log on a failed replay (it used to write
    `2` for `1 + 1 + 1`).
    **Breaking for implementors and callers of `GeometricStore`:**
    `fn append_operation(&mut self, delta: StateDelta) -> Result<(), DeltaApplyError>`
    and `fn save_snapshot(&mut self, state: &GA3, clock: &VectorClock) -> Result<(), DeltaApplyError>`
    (were `()`); `MemoryStore::get_current_state(&self) -> Result<Option<GA3>, DeltaApplyError>`
    and `recover_state(store) -> Result<Option<RecoveryResult>, DeltaApplyError>`
    (were `Option<…>`). Implementors return the verdict; callers handle
    `Err` — an unseeded store is seeded with `save_snapshot` first.
    `MemoryStore` is the only implementor of the Rust trait.
    **What the log guarantees** — round 3 wrote one replay rule, round 4
    found four P1s in it and wrote four rules, and round 5 found four P1s
    in those — two in the store's snapshot rule (R5.1, R5.2), one in the
    rotor's distance (R5.5), one left in the magnitude projection (R5.6)
    — so it is stated once, in the module docs of
    `cliffy_protocols::storage`, and is this:
    - *An operation is one tick of its source.* Its `to_clock` is its
      `from_clock` with the source's count up by exactly one, every other
      count equal; anything else is refused with the new
      `DeltaApplyError::NotOneTick`, at append and at replay. A delta that
      claims two ticks cannot vouch for the first — `+3: {} → {a: 2}`
      arriving first hid `+5: {} → {a: 1}` as a duplicate: state `13`
      where test order gives `18` — and one that claims none can never be
      recognised as applied: round 3 applied `+1: {} → {}`; it replayed
      `2`, and `3` once that recovery was saved as the snapshot. That is
      reversed.
    - *Clocks are their ticks.* Every comparison reads an absent entry as
      zero — `{a: 1, b: 0}` is `{a: 1}` and `{b: 0}` is empty.
      `at_or_before` used to compare structurally for equality: a
      redelivery padded with a zero entry was applied twice (`3`, and `4`
      after a snapshot), and an empty prerequisite padded with one was
      refused as missing. `VectorClock::same_ticks` names the by-value
      equality, and `==` is that equality too (review round 5, Q1: round
      4 had left `Eq` on the map, and a padded snapshot was refused as
      another clock); `.clocks ==` compares the maps.
    - *Replay is a function of the log.* From the snapshot, each recorded
      operation in turn is skipped when the state's clock covers it,
      refused with `DeltaApplyError::MissingPrerequisite` when the clock
      does not reach its `from_clock`, and otherwise applied — one rule,
      shared by both replay paths and by append, which checks the delta's
      shape first and then replays (review round 5, R5.11). An operation
      the clock already covers is refused at append with
      `DeltaApplyError::DuplicateOperation`. Concurrent operations are
      composed in log order; this is an operation log, not a CRDT merge —
      a rescale and an addition do not commute.
    - *A snapshot is a checkpoint.* `save_snapshot` takes a state and a
      clock only when the store's own log has them: on an empty store,
      any state of eight finite coefficients — the seed; afterwards a
      pair equal to what the log has at a prefix reachable from the
      latest snapshot. Round 4's rule was that the clock cover a prefix
      of the log, and the value was the saver's to choose. Round 5: a
      copy of the seed resaved after a compaction rolled the state back
      from an acknowledged one and let a redelivery in (R5.1); a clock
      naming a tick only a pending operation brings skipped that
      operation on replay (R5.2); the right clock with another value
      recovered `1000` where the log said `1.000001` (R5.9). None is
      taken now — the store reproduces what it is given, or refuses it
      with `SnapshotNotPrefix`; a non-finite state with the new
      `SnapshotNotFinite`, where `NaN` was saved, compacted and
      serialized as `null`. Saving the recovered state, and compaction,
      change nothing. A peer's snapshot is not a checkpoint of this
      store: to start from one, start from an empty store. Pruning never
      removes the latest snapshot — with `max_snapshots: 0` the seed was
      pruned as it was saved, and the store then refused its first
      append (R5.3). And the store runs in a browser (R5.4): a
      snapshot's timestamp is read from `MemoryStoreConfig::now_ms` —
      the system clock where there is one, `0` on `wasm32-unknown-unknown`,
      where `SystemTime::now` panics and seeding a store, the one thing
      it needs first, panicked with it. `cliffy-wasm/tests/wasm_store.rs`
      seeds, appends, recovers and compacts in Chrome and Firefox.
    Where the old numbers come from, as they differ by revision — two
    concurrent `+1` from one base over `1`, compaction at one operation:
    on `develop` (`9cc98eb`) the cache applied both, state `3`, though its
    strict replay would not have; round 2 of this PR removed the cache,
    and the next compaction then dropped the second operation as
    "covered" — state `2` for a log that says `3` (`281de6d`); round 3
    repaired the rule, state `3`. A duplicate `A: 1` delivered before a
    compaction was applied twice by both older revisions (`3`); after one,
    `3` on `develop` and `2` at `281de6d`; it is refused now. (Review
    round 4, R4.14: the round-3 entry attributed the `2` to `develop`.)
    `operations_since` returns what the given clock does not cover, so a
    peer at `{a: 1}` learns of a concurrent `{b: 1}`. **tsukoshi's
    `MemoryStore` is a separate implementation and shares none of this**:
    it still caches a current state, replays only operations strictly
    after the snapshot's clock, and its `appendOperation` returns `void`
    (BACKLOG).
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
    (`verify(0)` used to return a vacuously verified report). A rare
    invariant's `verified` is the estimator's verdict and nothing else
    (round 2): the raw `failure_rate < bound` comparison used to be OR-ed
    in, by which one clean sample "verified" any bound — at confidence
    `0.0`, beside an `Inconclusive` verdict. Review round 3 states which
    interval decides — amari-flynn's Hoeffding one at a fixed 95%,
    `p̂ + sqrt(ln(40)/(2n)) <= bound` — and labels the report's Wilson
    interval and its gap-tail confidence as the separate diagnostics they
    are (R3.16): the latter is `max(0, 1 − 2·exp(−2n(bound − p̂)²))`,
    floored at zero — one clean sample against a bound of `0.1` reads
    `−0.96` before the floor and `0.0` in the report (review round 4,
    R4.16). A `Skipped` sample is a non-failure, the probability
    unconditional over the attempts (R3.20). The rule reaches JavaScript
    too (review round 5, R5.18): `testRare`'s `verified` is the
    estimator's verdict — it was `failureRate <= bound`, by which one
    clean sample verified any bound — and `testRare` and `testImpossible`
    answer an error on zero samples, where they returned a report with
    `verified: true` and `failureRate: NaN`. `verify_invariant!` asserts
    that no sample violated the invariant, and not that a bound is
    verified; its doc says so (BACKLOG: an explicit inconclusive
    outcome).
  - **The wasm32 test lane runs** (review round 2). The integration target
    had 16 compile errors on `develop` (one more at this PR's first head)
    and registered zero tests; both browser steps in CI exited 1 behind a
    green job (`continue-on-error`). Fixed, converted to
    `#[wasm_bindgen_test]`, the soft-fail removed from both CI steps; four
    tests that had asserted nothing now assert. A unit-sphere projection
    lands on the sphere for a multi-`MAX` point through both surfaces —
    `cliffy_test::unit_sphere().project` and `cliffy_wasm::unit_sphere()
    .project` returned the zero vector — and for a `1e-200` point, which
    came back unprojected.
  - **Manifold surfaces: one implementation, three defects, and what
    moved** (review round 5). Round 4 made the wasm `Manifold` a wrapper
    over the Rust one and wrote that distance, description and verdict
    were as before. They were not, at the tolerance, and the wrapper
    shipped three defects to JavaScript: the correction — what to add to
    a point to reach the manifold — was stored with `e3` before the
    bivectors, so `2 e₃`'s correction came out in the `e12` slot (R5.7;
    `GeometricError::correction` is in GA3 basis order now); a normal
    scale factor still overflowed the projection, `3 e₁` onto `MAX`
    giving `inf` (R5.6); and the forbidden grades of a pure vector or
    bivector were measured by squares that underflowed — a `1e-200`
    scalar was distance `0` from a pure bivector, `Pass`, its
    "projection" unchanged (R5.8). With those measured properly, two
    changes at the default tolerance are disclosed (R5.15): two residuals
    each under it and together over it now project to zero
    (`[8e-11, 1, 0, 8e-11]` → `[0, 1, 0, 0]`; `develop` left both); and
    a verdict within a rounding of the tolerance moves — on 10,000 points
    placed exactly at `1e-10` in forbidden grades, `649b002` against this
    PR flips 4,129, 3,561 from fail to pass and 568 from pass to fail
    (`tools/measure/manifold`).
  - **Review round 3** (code HEAD `355e1ce`): twenty-one findings, each
    replayed with the reviewer's harness before any fix. Six were P1: a
    subnormal point projected to NaNs — the round-2 fallback multiplied
    by `1/largest`, which overflows to `inf` once `largest` is small
    enough — and a NaN point verified `Pass` — the distance reduction
    folded with `f64::max` — on both public surfaces, with no manifold
    test in the browser-run suite; compaction dropped an acknowledged
    concurrent operation; `append_operation` accepted a delta whose causal
    predecessor was absent; the fidelity tolerance, rounded, admitted a
    relative error of `2e-10`; and a rotation below the axis cutoff was
    replaced by the identity. The rest are recorded at their sites above.
    Four of the author's own claims did not survive the round and are
    corrected where they stood: the oracle's tally (R3.8), the
    integer-grid domain (R3.9), `since = "TBD"` failing a lint it passes
    (R3.17), and the typed rotor's "one ulp" (R3.7).
  - **Review round 4** (at `649b002`; code HEAD `4c05ff6`): eighteen
    findings, each replayed with the reviewer's harness before any fix.
    **Not converged — 7 P1, 9 P2, 2 P3, and five of the seven in round
    3's own fixes.** The P1s: a zero-padded clock bypassed duplicate
    detection; a two-tick delta hid an unseen operation as a duplicate;
    an operation without a tick replayed once per snapshot; a snapshot
    that was not a prefix of the log redefined pending operations; the
    typed rotor's bound failed at the hemisphere boundary, compared as
    representatives; a `NaN` in a slot no constraint read verified
    `Pass`; and a finite magnitude target manufactured `inf` and `NaN`
    (on `develop` too). The contract is stated above and in the module
    docs; the store gained a seeded model test, said here to fail if any
    of its three rules was removed — round 5 showed that it did not
    (R5.10; see the next entry). The wasm `Manifold` — a second implementation
    of the Rust one's rules, into which each of their defects had to be
    fixed twice — is now a wrapper over it. Three more of the author's
    claims fell and are corrected where they stood: the 14 flipped
    magnitudes "bit-identical" (two are; R4.13), the compaction `2`
    attributed to `develop` (it is this PR's own `281de6d`; R4.14), and
    the removed helper described as an unconditional logarithm (it had an
    additive fallback; R4.15); and the round-4 contract promised that
    copying the replay harness replayed every number, which two of its
    six modes did not (R4.18).
  - **Review round 5** (at `53f8c9f`; code HEAD `c28599c`): eighteen
    findings, each replayed with the reviewer's harness before any fix.
    **Not converged — 8 P1, 7 P2, 3 P3.** Of the eight P1s, four sat in
    round 4's own fixes — the snapshot rule twice (R5.1: a copy of the
    seed resaved after a compaction rolled the state back; R5.2: a clock
    naming a pending operation's tick), the rotation distance (R5.5: it
    chose its representative by the dot product), and the magnitude
    projection, which checked the factor and not the product (R5.6); one
    was a defect round 4 had newly shipped to JavaScript, the
    correction's layout (R5.7); three were on paths round 4 had made
    required or reachable — seeding the store, which panicked in a
    browser (R5.4), the retention of the latest snapshot (R5.3), and the
    forbidden grades' norm (R5.8). And the model test that round 4
    called mutation-checked refused 6,521 of its 7,239 ordinary appends
    unnoticed — it ticked a clock with `merge`, which keeps the larger
    count — and never once offered a missing prerequisite; the mutants it
    was said to detect survived it (R5.10). The author had also watched
    R5.1 happen inside that model test — a state going backwards after a
    compaction and a snapshot — and adjusted the model to it. The model
    is rewritten to predict every outcome before the store is called and
    to count every kind, with the counts asserted; its mutation check is
    in the tree (`tools/measure/store`: eleven of twelve mutants killed,
    one equivalent through the public API). Measurement code is in the
    tree under `tools/measure` — the differential harness and its exact
    oracle, the manifold's near-tolerance script, the store's mutants,
    the history probes with their recorded outputs (Q8, R5.16). Three of
    the author's statements fell and are corrected where they stood: the
    round-4 entry's "distance, description and verdict are as before"
    (R5.15), "one part in `1e20`" (R5.13), "the loosest accepted case"
    (R5.14). Advisories taken: the JavaScript estimator policy (R5.18)
    and the sampler comment (R5.17).
  - `Vector::mv` is private; test code uses `as_multivector()`.
- Adoption evidence (review round 5): the full matrix at `8d3e436`
  (code `c28599c`), and the gate on both toolchains again at `6ac43d1`,
  which since changed two tests' assertions, comments and one doc
  comment. **403
  nextest + 1 ignored + 32 doctests green on the pinned nightly AND
  stable (1.101.0)** (390 before the round, 313 on `develop`; the
  ignored one is the in-tree sweep
  measurement, run on demand with `--release`), clippy `-D warnings
  --all-targets --all-features` both lanes, rustdoc `-D warnings` both
  lanes, **wasm lane in headless Chrome and Firefox — lib 2/2,
  `wasm_tests` 48/48 and `wasm_store` 2/2 in each, zero rustc warnings
  on the wasm32 target**
  (run with Nix-provided `chromium`/`chromedriver` and
  `firefox`/`geckodriver`; wasm-pack's own downloaded driver does not
  start on this host), `cliffy-tsukoshi` typecheck + build + 174 vitest,
  the examples workspace typecheck + 13 builds, `create-cliffy` build.
  Parity fixture `observation-set-parity.json`: 11 cases byte-stable,
  one added (`rotor_scale_invariant`) — md5 `680b14bd…`;
  `ts-emitted-wire.json` `5f224136…` — both byte-identical before and
  after the run. The bit-level changes above were measured with the
  review's differential harness and its exact oracle — in the tree as
  `tools/measure/differential`, which reproduces them at `c28599c`
  (`recorded/check-c28599c.txt`); they are documented here, not denied.
  The sweep's two numbers come from `typed_rotor_sweep_measurements`,
  the near-tolerance counts from `tools/measure/manifold`, the mutant
  count from `tools/measure/store`.
- Stable-lane lint repairs required by clippy 1.101.0 on code this change
  does not otherwise touch (behaviour-identical): `ui_organism.rs` index
  loops iterate the grid directly (`needless_range_loop`), and the
  `propagation` bench moves its tick counter into the subscription
  (`redundant_clone`).

### Removed (breaking — WS-A, Amari 0.25 adoption)

- `cliffy_protocols::delta::compute_delta_compressed(&from, &to) -> GA3`
  (public in 0.4.0; review round 3, R3.14). On `develop` it had two
  paths and tagged neither (review round 4, R4.15; the round-3 entry
  described only the first): when `‖from‖ >= 1e-10` it returned the
  scalar `ln(‖to‖ / ‖from‖)` — a ratio, so `NaN`, `inf` and subnormal
  factors included — and otherwise the plain difference `to - from`, so
  `0 → 2` gave `2.0` and `1e-11 → 2` gave `1.99999999999`, not a
  logarithm. A caller could not tell which it had. Replace with
  `compressed_transform(&from, &to) -> Option<GA3>`, `None` when the
  factor is not computable; to carry a transition, build the delta with
  `StateDelta::between`, which chooses the encoding — and tags it — or
  refuses the pair.
- `GeometricStore::append_operation` and `GeometricStore::save_snapshot`
  return `Result` (see Changed); `DeltaApplyError` gains
  `MissingPrerequisite`, `DuplicateOperation`, `NotOneTick`,
  `SnapshotNotPrefix` and `SnapshotNotFinite`. A delta without a tick, or
  with more than one, is no longer recorded; a caller that built deltas
  with empty clocks must give each one tick of its source.
- `MemoryStoreConfig` has a fourth field, `now_ms` (review round 5, R5.4): a
  struct literal without `..` does not compile.
- `GeometricError::correction` is in GA3 basis order — `[s, e1, e2, e12,
  e3, e13, e23, e123]` — where `e3` came before the bivectors (review
  round 5, R5.7). It is serialized; a stored array in the old order names
  the wrong blades. On `develop` the wasm error carried zero vectors and
  nothing depended on the order.
- `testRare().verified` is the estimator's verdict, not
  `failureRate <= bound`; `testRare` and `testImpossible` throw on zero
  samples (review round 5, R5.18).
- `VectorClock`'s `==` is by value: `{a: 1, b: 0}` equals `{a: 1}` to
  `==` as to every other comparison (review round 5, Q1).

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
