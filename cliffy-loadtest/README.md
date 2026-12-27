# cliffy-loadtest

Scale testing for distributed Cliffy state: simulates 100 to 10,000+
concurrent replicas, each holding the salvaged `ObservationSet` CRDT, and
converges them over simulated networks with a **value oracle** — every
replica must hold exactly the union of all emitted observations.

> **What "converged" means here.** Not "distance to user 0 is small" and
> not "the loop ran". A run is converged iff every replica's set equals
> the set of every observation emitted during the run, and the
> deterministic projections (`scalar_mean`, `vector_mean`, `rotor_consensus`)
> are bit-identical on every replica. The merge is a true join-semilattice
> (union); the render is geometric.
>
> Before October 2026 this crate merged raw multivectors with `(a + b) / 2`
> under a comment calling it a "CRDT merge via geometric mean" — the exact
> non-semilattice doctrine the August 2026 salvage executed — and its
> convergence test asserted a loop counter while CI's scale lines selected
> zero tests. See RABBIT_HOLE_2026-10-16, "The Instrument That Was Never
> Run". Everything below is the rebuilt instrument.

## Features

- **Real CRDT replicas**: each simulated user holds a `cliffy_protocols::
  ObservationSet`; sync ships anti-entropy *deltas* (only the entries the
  receiver lacks), version-gated so an up-to-date pair exchanges nothing.
- **Network simulation**: full-mesh / star / hierarchical / random / ring
  topologies; latency models with jitter and packet loss. Lost messages are
  repaired by later rounds — and a run that does *not* converge says so.
- **Value-oracle convergence**: asserted against the emitted union, never
  against an arbitrary reference.
- **`cliffy-test` integration**: per-replica invariants on end state, in
  cliffy-test's own verdict vocabulary.
- **Reports**: text / JSON / markdown via `ScaleTestReport::format`.

## Quick start

```rust
use cliffy_loadtest::{LatencyModel, NetworkTopology, Simulation, UserBehavior};
use std::time::Duration;

let mut sim = Simulation::new(100, &UserBehavior::Random { ops_per_second: 10.0 })
    .with_topology(NetworkTopology::FullMesh)
    .with_latency(LatencyModel::local());

// Emit 10 observations per user, then gossip until every replica holds
// the union (or 60 s elapse).
let result = sim.run_until_converged(Duration::from_secs(60), 10);

assert!(result.converged);
assert_eq!(result.replicas_missing_any(), 0);
println!("{} users, {} observations, {} sync rounds, {:?}",
    result.user_count,
    result.emitted_observations.len(),
    result.convergence_metrics.sync_rounds,
    result.total_duration);
```

### Check a per-replica invariant

```rust
use cliffy_loadtest::SimulationResult;
use cliffy_test::error::GeometricError;
use cliffy_test::result::TestResult;

let report = result.verify_replicas("non-empty", |replica| {
    if replica.is_empty() {
        TestResult::Fail(GeometricError::new(1.0, "empty replica"))
    } else {
        TestResult::Pass
    }
});
assert!(report.verified);
```

### Pre-built scale scenarios

```rust
use cliffy_loadtest::scenarios::ScaleTestScenario;

let report = ScaleTestScenario::scale_100().run_with_report();
println!("{}", report.format(cliffy_loadtest::ReportFormat::Markdown));
```

## Network topologies

```rust
use cliffy_loadtest::{LatencyModel, NetworkTopology};

let mesh = NetworkTopology::FullMesh;
let star = NetworkTopology::Star { coordinator_index: 0 };
let ring = NetworkTopology::Ring;
let gossip = NetworkTopology::Hierarchical { fanout: 10, levels: 3 };

// Preset latency models: local (0% loss), lan (0.1%), wan (1%), mobile (5%),
// or a custom mix:
let lossy = LatencyModel::custom(30.0 /*base ms*/, 5.0 /*variance*/, 0.05 /*loss*/, 0.0 /*jitter*/);
```

## The scale tests

`tests/scale.rs` holds the `#[ignore]`d tests CI runs with `--ignored`.
Each asserts the union oracle. Measured on the reference machine, 2–10
observations per user, no packet loss:

| Test | Users | Topology | Rounds | Wall | Resident |
|---|---|---|---|---|---|
| `scale_100` | 100 | full mesh | 1 | ~0.06 s | small |
| `scale_1000` | 1,000 | full mesh | 1 | ~2 s | small |
| `scale_2000` | 2,000 | hierarchical, fanout 10 | 7 | ~5 s | ~3.2 GB |
| `scale_10000` *(local only)* | 10,000 | hierarchical, fanout 10 | 8 | ~2.5 min | **~68 GB** |

CI runs the first three (and a lossy-mesh honesty test), each selected
with `--exact`. Two findings the instrument produced about itself:

- **Memory, measured three ways.** A replica's `ObservationSet` costs
  **~240–300 bytes per held entry** — a `BTreeMap` over a 24-byte key and
  a 136-byte observation (243 B/entry at the simulator's key distribution,
  301 B/entry for a single 4M-entry set). The simulator's synchronous
  round then clones *every* set into a round snapshot, so process memory
  approaches **2× the sets** while a round runs. At 10,000 users × 2
  observations (2×10⁸ entries) the process peaked at **~68 GB** — far
  over a 7 GB CI runner even before the snapshot is counted. That is the
  cost of "everyone holds the whole document" at the founding number:
  `scale_2000` is where CI stops, and `scale_10000` remains as the local
  measurement of it.
- **Full mesh is infeasible at 10,000 users** regardless of memory: the
  first round ships ~2×10⁸ delta entries. A gossip topology with O(10)
  neighbours per peer is what a real 10,000-user deployment looks like.

`scripts/assert-scale-selectors.sh` runs first in CI and fails the job if
a tier's `--exact` selector resolves to anything but exactly one test. (A
bare `scale_100` also matches `scale_1000`/`scale_10000` — an earlier CI
run ground the 1000-user mesh inside its "100-user" step. The same
substring bug produced a "~7.5 min" misreading of `scale_1000`, whose real
cost is 2 s.) Before WS-L these selectors matched zero tests behind
`|| true` and the job stayed green for nine months.

## License

Apache-2.0
