# Review Contract — PR #367 Round 1 (WS-L: `cliffy-loadtest` salvation)

- **Target**: repo `Industrial-Algebra/Cliffy`, branch
  `feature/ws-l-loadtest-salvage`, PR **#367**. Base: `develop` @ `9cc98eb` (the
  merge-base). **HEAD under review: the tip of the branch at dispatch** — the commit
  that adds this contract; the source tree was last touched by `c329a55`/`71ba859`
  (line numbers below are pinned there). Cumulative diff: `git diff 9cc98eb...HEAD`
  (14 files, +1420/−270, plus this contract).
- **Record**: PR **#367** — findings post as inline PR comments anchored to the head
  SHA (`gh pr view 367 --json headRefOid`); the review body (`gh pr review 367
  --comment`) carries the findings index, the claims verdict (attacked / verified /
  unverifiable, per claim) and the ambiguity footer. Post BEFORE triage.
- **Round**: 1. **Breaker: 12 rounds** (operator value 2026-10-13). No prior
  dispositions exist — this is the first review this PR has had.
- **Severity scale (governs):** **P1 blocking** — wrong result, unsound claim, panic
  path, security. **P2 should-fix** — fragile, over-claimed docs/tests, contract
  violation. **P3 advisory** — style, naming, small cleanup. Convergence = a round
  with zero P1/P2.
- **Your clone and evidence**: `/tmp/review-wsl-r1/repo` (already at the head SHA —
  verify with `git rev-parse HEAD` and `git status --porcelain`), evidence directory
  `/tmp/review-wsl-r1/evidence/`. Never write inside `/home/lucien/working/…` (the
  author's checkout), never push, never modify the PR branch. Retain every probe
  (source, command, environment, original output) under the evidence directory.
- **Context**: the authoring session is also the PR's author. Its summary — and the
  PR body it wrote — is not evidence. The PR's subject is a simulator whose
  convergence test asserted `check_count > 0` for nine months; the claims below are
  the replacement oracle and the measurements it produced. They deserve the same
  scepticism the fossil got.

## Author's pre-round self-audit (fixed before this dispatch; recorded for a complete record)

Each was verified firsthand before the fix. You are still asked to check the
corrected claims independently — a self-audit note is not a disposition.

- **A1 — "the replication law" was over-claimed (`3b90618`).** The PR said "a G-Set
  replicated to every peer costs ~340 bytes per (replica × observation) held",
  derived from end-of-run process RSS. Measured separately: one 4M-entry
  `ObservationSet` = 301 B/entry; the simulator's final shape (2,000 × 4,000, v4
  keys) = 243 B/entry steady and 486 B/entry during a sync round (= 2×, because
  `sync_round` deep-clones every set); the whole simulator at 10k × 2 = 340 B/entry.
  So ~340 is a process-peak figure, not the set's cost. Restated in README,
  CHANGELOG, `scale.rs`, `sync_round` docs and the CI comment. The CI-ceiling
  conclusion (10k × 2 is ~50–60 GB as sets alone) stands. See C10.
- **A2 — stable clippy was red (`c329a55`).** `94ae665` added
  `assert_eq!(lossy.loss_rate, 0.05)`; `RUSTUP_TOOLCHAIN=stable cargo clippy
  --workspace --all-targets --all-features -- -D warnings` failed with `strict
  comparison of f32 or f64`. CI was green because clippy ran only on the pinned
  nightly. Fixed with `to_bits()`; CI's stable matrix lane now runs clippy
  (`ci.yml:89-97`). See C14.
- **A3 — three dead dependencies (`71ba859`).** `cliffy-loadtest` declared
  `amari-core` (made dead by this PR), `cliffy-core` and `instant` (pre-existing
  phantoms) with zero using files. Removed. See C17.
- **A4 — the CHANGELOG honesty note overstated (this commit's parent).** It said
  0.4.0 reached the crate "as a version bump only"; `git diff --stat v0.3.0..v0.4.0
  -- cliffy-loadtest` shows seven files, +136/−71. What is true: the fossil merge
  survived 0.4.0. Restated. See C20.

## Claims under scrutiny (verbatim from the PR body / CHANGELOG / code docs; lines at HEAD)

### The oracle

**C1.** "Replica state: `ObservationSet`; merge = union; **converged ⟺ every replica
holds exactly the union of emitted observations** (value oracle), bit-identical
projections. \"Divergence\" = missing fraction — a quantity with meaning."
Code: `cliffy-loadtest/src/simulator.rs:472-490` (`check_convergence`):
`held` counts a replica's entries **whose key is in `emitted`**; `missing = 1 −
held/union_len`; `converged = worst <= self.convergence_threshold`
(`:489`). `DEFAULT_CONVERGENCE_THRESHOLD = 1e-10` (`src/lib.rs:44`);
`with_threshold` clamps to `[0, 1]` (`simulator.rs:371-372`).
Attack: the flag checks ⊇ at a threshold. The "exactly" (⊆) half and the bit-identical
projections are asserted by *tests* (`tests/convergence.rs:45,66,86,144`), not by
the flag. With `with_threshold(0.5)` is `converged == true` while replicas lack up
to half the union — and does any doc state that the flag means "within threshold"?
Is `converged` ever `true` with `emitted` non-empty and a replica holding a foreign
observation? Say exactly which property each of {flag, test oracle} establishes.

**C2.** "The simulator is an `ObservationSet` client … Until now it merged raw GA3
values with `(a + b) / 2`." — `SimulatedUser::merge` (`simulator.rs:174-183`) is
`ObservationSet::merge`. Attack the *deletion*: `grep -n "amari\|GA3\|geometric
mean\|geometric_mean\|0\.5 \*|\* 0\.5"` over `cliffy-loadtest/src` — the only hits
should be the crate-doc history at `simulator.rs:19-20`. Concept vocabulary, not
imports: is any remnant of the "mean merge" idea left in `network.rs`,
`scenarios.rs`, `metrics.rs`, `report.rs` (a "divergence" still defined as a
distance to a reference user, a `convergence_rate`…)? At `9cc98eb`, what exactly did
`test_simulation_convergence` assert?

**C3.** "Anti-entropy deltas: new `ObservationSet::{delta_from, merge_delta}` in
cliffy-protocols, proven equal to full merge." —
`cliffy-protocols/src/observation.rs:488-514`; tests
`cliffy-protocols/tests/anti_entropy.rs`; `insert` at `:466`, `merge` at `:478`.
Attack: for all `a`, `b` — `b.merge_delta(&a.delta_from(&b))` must equal
`b.merge(&a)` in resulting set **and** in return value. Include same-key–different-
payload inputs: does `merge` keep the local entry or overwrite; does `merge_delta`
agree? Is `anti_entropy.rs` a value oracle (set equality against an independently
computed union) or an agreement oracle (`merge_delta` compared with `merge`, which
could share a bug)? Enumerate its assertions and say which can fail.

**C4.** "Version-gated pairs: steady state is O(n²) integer compares." / "an
up-to-date pair exchanges nothing" / "dropped messages don't advance the gate."
Code: `simulator.rs:185-210` (`receive_delta`, `needs_delta_from`),
`:608-646` (`sync_round`; snapshot `:615`, versions `:620`, drop `:637-639`).
The gate is sound only under the invariant **"`last_synced_from[peer] = V` ⟹ this
replica holds every entry `peer` held at version V"**. Attack: (a) does `version`
change iff the set changes on *every* mutation path — `generate_operation`
(`:153-172`), `merge` (`:177`), `receive_delta` (`:187-200`)? (b) `snapshot` and
`versions` are collected in two passes — can a replica mutate between them (rayon?
no — but say why)? (c) Construct a trace — lossy channel, within-round iteration
order, a user that both emits and receives in one round — where the gate skips a
peer that has something new, so the run reports non-convergence or a false
`converged`. A randomized differential probe (gate on vs. gate off, same seed and
drop sequence, compare `final_states`) is the strongest form. (d) `receive_delta`
advances `last_synced_from` even when `absorbed == 0` — correct, or a hole?

**C5.** "Results move replica sets out of the simulation rather than cloning them (a
10k-replica run holds one copy, not two)." — `finish` (`simulator.rs:423-455`,
`std::mem::take` at `:439`).
Attack: after any `run*` returns, `Simulation` keeps `emitted`, each user's
`version` and `last_synced_from`, but empty sets. Is a second `run*` on the same
`Simulation` coherent — what does it report (does `emitted` now contain entries no
replica holds → `missing_fraction = 1` → never converges)? Is single-use stated or
enforced? Reproduce with two consecutive `run_until_converged` calls.

**C6.** "Scenarios are emit-then-converge (`run_until_converged`): budget up front,
gossip to quiescence. The old loop emitted forever and could never converge under
loss." — `simulator.rs:499-548` (`run_until_converged`), `:549-595`
(`run_until_convergence`); `scenarios.rs:33` (`ops_per_user: Option<usize>`) and
`:188-189` (dispatch on `None`).
Attack: (a) reproduce both halves — `run_until_convergence` under `lan()` loss hits
timeout without converging; `run_until_converged` under the same loss converges or
times out, never spins. (b) `ops_per_user: None` → the old loop: is that the
DEFAULT for `ScenarioConfig`, i.e. does an unchanged caller of `Scenario::run` get
the non-terminating behaviour by default? Is that a behaviour change from `9cc98eb`
(what did `Scenario::run` do there)? (c) `run_until_converged` with zero emissions
— trivially converged; stated? (d) Does `convergence_metrics.sync_rounds` count
what its name says on both paths?

**C7.** The ground-truth log: `record_new_emissions` (`simulator.rs:455-469`) builds
`emitted` by reading each **replica's own set** (`obs.seq >= start`). The oracle is
"every replica holds the union of emitted observations".
Attack oracle independence: the reference set is derived from the structure under
test. Can a merge bug hide from an oracle built by reading the replicas (e.g. an
entry lost from *every* replica including its author would never enter `emitted`)?
Would `generate_operation` returning the observation into an independent log be the
sound construction? Is this an agreement oracle in disguise — say which.

**C8.** "`cliffy-test` wired for real: `SimulationResult::verify_replicas` —
per-replica invariants on end state." — `simulator.rs:248-312`.
Attack: what does it return; can it FAIL, and does a failure surface (value oracle)
or is anything swallowed (`unwrap_or`, `|| true`, a count that is never asserted)?
Feed it a deliberately violated invariant and show the result. Mutation: make the
invariant always-pass and always-fail — are both distinguishable?

### Measurements

**C9.** "**First measurements ever** (`--exact`, reference machine): 100 users ~0.06
s; 1,000 users (full mesh) ~2 s / 1 round; 2,000 users (hierarchical gossip, fanout
10) 7 rounds / ~5 s / ~3.2 GB; **10,000 users 8 rounds / ~2.5 min / ~68 GB** (local
only). Full mesh is infeasible at 10k (~2×10⁸ first-round delta entries)."
Reproduce the CI tiers with the EXACT CI invocations (`ci.yml:380-408`): `scale_100`,
`scale_1000`, `scale_2000`, `lossy_mesh_reports_missing_fraction`. Rounds and
convergence are the claims; wall time is incidental (another review runs
concurrently on this host). **Do NOT run `scale_10000`** — ~68 GB resident, ~2.5
min, and it would starve the other review. For the full-mesh-infeasibility claim,
reason from the code (what a round would ship) or measure a reduced tier; say which.

**C10.** (Restated in A1.) "A replica's `ObservationSet` costs **~240–300 bytes per
held entry** — a `BTreeMap` over a 24-byte key and a 136-byte observation (243
B/entry at the simulator's key distribution, 301 B/entry for a single 4M-entry
set). The simulator's synchronous round then clones *every* set into a round
snapshot, so process memory approaches **2× the sets** while a round runs. At
10,000 users × 2 observations (2×10⁸ entries) the process peaked at **~68 GB**."
Reproduce with the two probes at the end of this contract (put them in a scratch
crate under your evidence dir; path deps into YOUR clone). Attack: is the key 24
bytes and `Observation` 136 (`size_of`)? Is 243 vs 301 explained by key
distribution / node fill, or by something else? Is "approaches 2×" right for the
simulator as well as the reconstruction (the author's simulator runs showed
`VmHWM == VmRSS` at end — explain that)? Is the "~50–60 GB as sets alone"
arithmetic in `tests/scale.rs:118-127` right?

**C11.** "`sync_round` … the round costs O(n² · keys) lookups rather than O(n³)
clones", with the new cost note "the round snapshot below is a DEEP CLONE of every
replica's set — O(total state) time and up to 2× resident memory per round, even at
steady state." — `simulator.rs:594-607` (docs), `:613-622` (snapshot).
Attack the complexity statement as written (n = users, s = set size: what is a
steady-state round exactly — n clones of O(s) + n·fanout gate checks + how many
`delta_from` scans?). Is a copy-on-write snapshot (`Arc<ObservationSet>` per user +
`Arc::make_mut` on absorb) a drop-in that removes the clone — advisory, P3 unless
you find a correctness consequence.

### CI and the instrument's wiring

**C12.** "Real scale tests … `#[ignore]`d, named for their CI selectors, asserting
the oracle. `scripts/assert-scale-selectors.sh` **fails CI if a selector matches
zero tests** … and now asserts each tier's `--exact` selector resolves to exactly
ONE test, because a bare `scale_100` also matches `scale_1000`/`scale_10000`/
`scenario_scale_100_and_1000_converge`."
Code: `tests/scale.rs` (`assert_union_oracle` `:28-48`, tiers `:88,96,109,127`),
`scripts/assert-scale-selectors.sh`, `ci.yml:321-408`.
Attack by mutation, in your clone: (a) rename `scale_1000` → `scale_1k` and run the
guard — must fail; (b) delete `--exact` from a tier line in the guard — must fail
with "expected exactly 1"; (c) `--ignored` AFTER `--` — move it before and show the
cargo error. (d) The guard greps `": test$"` on `--list` output — stable across
toolchains? (e) What does CI's "Run scale tests (non-ignored, fast)"
(`ci.yml:379-382`) actually execute — list the tests; does any of them assert the
oracle or are they compile guards? (f) `set -euo pipefail` with
`list=$(… || true)` — does a cargo *compile error* in the test target surface as
"0 tests" (correct) or as an empty string that `-ne 1` handles correctly? (g) Does
`assert_union_oracle` compare **sets** (keys) or only lengths?

**C13.** "CI's `|| true` / `continue-on-error` belts are gone." — `ci.yml`.
Repro: `grep -n "continue-on-error\||| true" .github/workflows/ci.yml` — remaining
hits are `:168` and `:172`. Say which job they belong to and whether it is in scope.

**C14.** (A2.) "CI: the Rust Tests matrix job now runs clippy `-D warnings` on its
stable lane." — `ci.yml:46-97`. And the scale job: "runs on PRs that touch the
instrument (dorny/paths-filter)", `timeout-minutes: 90` — `ci.yml:321-372`.
Attack: (a) `dorny/paths-filter@v3` is pinned by a **mutable tag**, not a commit
SHA — supply-chain posture versus the other actions in this file (`actions/checkout@v7`,
`dtolnay/rust-toolchain@master`): is the repo's convention tags or SHAs, and is a
third-party action by tag a finding here? (b) The job-level `if` admits every
non-draft PR; the per-step `if`s then no-op the steps when the filter is false —
does the job then report "success" having run nothing (a green check that ran
nothing — the class this PR is about)? Is that acceptable for out-of-scope PRs, and
is it *visible* as skipped vs. succeeded? (c) Is 90 minutes consistent with the tier
costs in C9 plus the guard's release build? (d) The matrix comment says the
floating `nightly` lane is a test canary; confirm the clippy step is gated to
`stable` only.

**C15.** "README rewritten against the shipped API and made falsifiable
(`tests/readme_samples.rs` compiles and runs every sample)." —
`cliffy-loadtest/README.md`, `tests/readme_samples.rs:17,51,58`.
Attack: enumerate EVERY fenced code block in the README (```` ```rust ```` and
```` ```toml ````/```` ```sh ````) and map each to the test. Any block not
compiled/run is a P2 against "every sample". Any prose statement not backed by a
sample (the measurements table, the "Resident" column, the loss presets) — list
them. Does the README's dependency/setup snippet match `Cargo.toml`?

**C16.** "RED by mutation: a no-op-merge mutant is killed by 3 oracle tests; the old
`check_count > 0` assertion passes it." Reproduce in your clone: make
`SimulatedUser::merge` a no-op (`let _ = other; false`), run
`cargo test -p cliffy-loadtest --test convergence` — count the failures (claim: 3);
restore. Second mutant: make `delta_from` return everything (`self.observations.values().cloned().collect()`)
— does any test notice (it should not change results; say whether that is correct
behaviour or a test gap)?

### Hygiene

**C17.** (A3.) "Dead dependencies dropped … `tokio`/`tokio-test`, `amari-core`,
`cliffy-core`, `instant`." — `cliffy-loadtest/Cargo.toml:12-25`.
Verify every remaining declared dependency has ≥ 1 using file (`cliffy-protocols`,
`cliffy-test`, `rayon`, `rand`, `uuid`, `serde`, `serde_json`) and that nothing
needed was dropped (a green `--all-targets --all-features` build is the check).
`Cargo.lock`: does dropping `amari-core` from this crate change anything else in
the lockfile (it should not — say what changed).

**C18.** "`ThroughputMetrics` … `delta_entries` / `record_bytes()`" —
`src/metrics.rs:67` (`delta_entries: usize`), `:100-102`
(`pub const fn record_bytes(&mut self, entries: usize)`), called at
`simulator.rs:642-644` with `absorbed` (a count of entries).
Attack: the method is named `record_bytes` and records entries. Is any
bytes-denominated quantity reported anywhere (`report.rs`)? Is a statement in the
README or a report field false because of the name?

**C19.** "**Matrix**: 331 nextest + 32 doctests on nightly AND stable, clippy `-D
warnings` both lanes, fmt, rustdoc 0 warnings." Reproduce on the pinned
`nightly-2026-08-14` AND `RUSTUP_TOOLCHAIN=stable`; expect `331 passed, 6 skipped`
(ignored scale tiers) and 32 doctests. Record each gate's own exit status.

**C20.** (A4.) CHANGELOG honesty note: "at the `v0.4.0` tag, `SimulatedUser::merge`
still read `(a + b) * 0.5` under the doc comment \"CRDT merge via geometric mean\"
(`cliffy-loadtest/src/simulator.rs:116-120` at that tag)" and "seven files,
+136/−71". Repro: `git show v0.4.0:cliffy-loadtest/src/simulator.rs | sed -n
'116,120p'`; `git diff --stat v0.3.0..v0.4.0 -- cliffy-loadtest`. The CHANGELOG
also carries two `## [0.4.0]` headings (`— 2026-09-10` and `— Planned`, the latter
pre-existing on `develop`) — in scope or not, say.

## Verification instructions

Each gate is ONE call whose **exit status is the producer's own** — log to
`$G=<evidence>/gates/<name>.log`, display filtered from the log, `echo "<name>
exit=$rc"`:

1. `cargo +nightly-2026-08-14 fmt --all --check`
2. `cargo +nightly-2026-08-14 clippy --workspace --all-targets --all-features -- -D warnings`
3. `RUSTUP_TOOLCHAIN=stable cargo clippy --workspace --all-targets --all-features -- -D warnings`
4. `cargo +nightly-2026-08-14 nextest run --workspace --no-fail-fast`
5. `RUSTUP_TOOLCHAIN=stable cargo nextest run --workspace --no-fail-fast`
6. `cargo +nightly-2026-08-14 test --doc --workspace`
7. `cargo +nightly-2026-08-14 doc --workspace --no-deps --all-features`
8. CI tiers, EXACTLY as CI (one call each):
   `cargo test -p cliffy-loadtest --release --test scale <tier> -- --exact --nocapture --ignored`
   for `scale_100`, `scale_1000`, `scale_2000`, `lossy_mesh_reports_missing_fraction`;
   then `bash scripts/assert-scale-selectors.sh`.
9. Mutations (C12, C16): snapshot (`git stash`/`git diff > file`), mutate, run,
   **restore and verify** `git status --porcelain` is empty and `git diff HEAD` is
   empty before the next mutation. A red caused by an unrelated failure is
   unresolved, not a kill.
10. **Do NOT run `scale_10000`.**

Trust (do not reproduce): wall-clock timings; the author's local 10k × 2 figures
beyond what C10's probes establish at reduced scale.

Do not: `git push` or any write against the remote; write under
`/home/lucien/working/`; fix anything — report, with a one-paragraph suggested fix.

### Probes for C10 (scratch crate `<evidence>/memprobe`, `cargo run --release -- <args>`)

`Cargo.toml`:
```toml
[package]
name = "memprobe"
version = "0.0.0"
edition = "2021"
[dependencies]
cliffy-protocols = { path = "/tmp/review-wsl-r1/repo/cliffy-protocols" }
uuid = { version = "1.24.0", features = ["v4", "serde"] }
```

`src/main.rs` — one large set, then its clone (`cargo run --release -- 4000000`):
```rust
use cliffy_protocols::observation::{Observation, ObservationSet, VectorObservation};
fn mb(name: &str) -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines().find(|l| l.starts_with(name))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(0.0) / 1024.0
}
fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let base = mb("VmRSS");
    let mut set = ObservationSet::new();
    for i in 0..n {
        let id = uuid::Uuid::from_u128(i as u128);
        let obs = if i % 2 == 0 { Observation::new_scalar(id, 0, 0.5) } else {
            Observation::new_vector(id, 0, VectorObservation { x: 0.1, y: 0.2, z: 0.3 })
        };
        set.insert(obs);
    }
    let after_set = mb("VmRSS");
    let _clone = set.clone();
    let after_clone = mb("VmRSS");
    println!("n={n}: set={:.0}MB ({:.0} B/entry) | +clone={:.0}MB (+{:.0} B/entry) | size_of ObservationSet={} Observation={}",
        after_set - base, (after_set - base) * 1048576.0 / n as f64,
        after_clone - base, (after_clone - after_set) * 1048576.0 / n as f64,
        std::mem::size_of::<ObservationSet>(), std::mem::size_of::<Observation>());
}
```

Simulator shape, with snapshot rounds (`users=2000`, `per=2`, `rounds=7` as
constants in the source — edit to taste; keep total entries ≤ 25M):
```rust
use cliffy_protocols::observation::{Observation, ObservationSet, VectorObservation};
fn mb(name: &str) -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines().find(|l| l.starts_with(name))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(0.0) / 1024.0
}
fn main() {
    let (users, per, rounds) = (2000usize, 2usize, 7usize);
    let base = mb("VmRSS");
    let all: Vec<Observation> = (0..users).flat_map(|u| {
        let id = uuid::Uuid::new_v4();
        (0..per).map(move |s| if s % 2 == 0 { Observation::new_scalar(id, s as u64, 0.5) }
            else { Observation::new_vector(id, s as u64, VectorObservation { x: 0.1, y: 0.2, z: 0.3 }) })
    }).collect();
    let after_log = mb("VmRSS");
    let reps: Vec<ObservationSet> = (0..users).map(|_| {
        let mut s = ObservationSet::new();
        for o in &all { s.insert(o.clone()); }
        s
    }).collect();
    let after_reps = mb("VmRSS");
    let entries = (users * all.len()) as f64;
    for _ in 0..rounds {
        let snap: Vec<ObservationSet> = reps.iter().map(|r| r.clone()).collect();
        let _ = snap.len();
    }
    let after_snaps = mb("VmRSS");
    println!("entries={:.0} | replicas={:.0}MB = {:.0} B/entry | after {rounds} snapshot rounds: rss={:.0}MB ({:.0} B/entry) hwm={:.0}MB ({:.0} B/entry)",
        entries, after_reps - after_log, (after_reps - after_log) * 1048576.0 / entries,
        after_snaps - base, (after_snaps - base) * 1048576.0 / entries,
        mb("VmHWM"), (mb("VmHWM") - base) * 1048576.0 / entries);
}
```

## Output format

Findings tagged **P1 / P2 / P3** under the severity scale above, each with
`file:line` at HEAD, an exact reproduction (command, input, observed vs. exact
expected) retained under the evidence directory, and a suggested fix. One inline PR
comment per finding at the head SHA. Review body: findings index (severity, one
line each), the **claims verdict** for C1–C20, and the **ambiguity footer** —
*ambiguities I resolved and how*. Your final message carries the full findings as
well.
