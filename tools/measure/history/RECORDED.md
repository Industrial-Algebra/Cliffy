# Recorded outputs

Each file is a probe's stdout at one revision of #366's branch, run with
`run.sh`. The probes assert nothing except by stopping: `snap.rs` unwraps
its save. The outputs are what the CHANGELOG cites. Revisions: `53f8c9f`
is the head round 5 reviewed and `649b002` the round-4 contract before it
— the store's code is the same at both — and `c28599c` the head after
round 5's triage.

## `ordered.rs` — the store

Seed `1 @ {}`, then `[×1e-6 by A, +1 by B]` (state `1.000001`); `n` is the
compaction threshold.

| Line | `53f8c9f` | `c28599c` |
|---|---|---|
| `n=1` save `2 @ {B:1}` after a compaction | `Ok`, state `2` | `Err(SnapshotNotPrefix)`, state `1.000001` |
| `n=2` same | `Ok`, state `2` | `Err(SnapshotNotPrefix)`, state `1.000001` |
| `n=3` same | `Err(SnapshotNotPrefix)` | `Err(SnapshotNotPrefix)` |
| `wrong`: save `999 @ {A:1,B:1}` | `Ok`, state `1000.0` | `Err(SnapshotNotPrefix)`, state `1.000001` |
| `partial`: over `[+1 by B, +4 by A]`, save `1 @ {A:1}` | `Ok`, state `2`, 2 pending, 1 replayed | `Err(SnapshotNotPrefix)`, state `6`, 2 pending, 2 replayed |

(Review round 5, R5.1, R5.2, R5.9.)

## `snap.rs` — a non-finite snapshot

Save `NaN @ {}`: `649b002` (and `53f8c9f`) saved it, recovered `NaN`,
compacted, and serialized `"state":[null, …]`, which does not read back;
`c28599c` answers `Err(SnapshotNotFinite)`, and the probe stops there.

## `replay_more.rs` — snapshots, order, the typed conversion

| Line | `649b002` | `c28599c` |
|---|---|---|
| save `2 @ {B:1}` over `[×1e-6 by A, +1 by B]` | state `0.0000020000000000000008`, nothing pending for the old snapshot | refused; state `1.000001` |
| `+3: {} → {A:2}` then `+5: {} → {A:1}` | both `Ok`, state `18` | `Ok`, `Err(NotOneTick)`; state `15` |
| the other order | `Ok`, `Err(DuplicateOperation)`; state `13` | `Err(NotOneTick)`, `Ok`; state `15` |
| half-turns with integer axes `1..=10`: negative typed scalar | 465 | 465 |

The `err` lines are the fidelity anchors of `FIDELITY_TOLERANCE`'s doc:
identical at both revisions.
