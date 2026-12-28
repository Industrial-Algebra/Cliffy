# Measurement code

Numbers in `CHANGELOG.md` that say *measured* come from code in the tree —
a test, or one of the tools here — not from a scratch file in a review's
evidence directory (review of #366, round 4 R4.18 and round 5 Q8, R5.16).
Each tool says what it measures; each `recorded/` directory keeps what it
printed, named by the revision it printed it at.

| What is measured | Where | How |
|---|---|---|
| The bit-level difference from `develop`: rotors, typed conversions, observations, norms, the spring grid | `differential/` | `run.sh <develop-checkout> <head-checkout>` |
| How far the typed conversion sits from the consensus (the doc of `TYPED_ROTOR_TOLERANCE`) | `cliffy-protocols/src/projection.rs` | `cargo test --release -p cliffy-protocols --lib typed_rotor_sweep_measurements -- --ignored --nocapture` |
| Verdicts near a manifold's tolerance, between two builds | `manifold/near.mjs` | build `cliffy-wasm/pkg` in each checkout, then `node near.mjs <old-checkout> <new-checkout>` |
| Whether the store's model test sees each rule of the log's contract | `store/mutate.py` | `python3 mutate.py <checkout>` |
| The store and the typed conversion on fixed inputs, at one revision | `history/` | `run.sh <checkout> probes/<probe>.rs` |

The probes in `differential/` and `history/probes/` are the review
harnesses' own sources, verbatim, so that the recorded outputs correspond
to them line for line. They are measurement code: not formatted, not
linted, not part of the workspace. Outputs depend on the platform's
`libm` by an ulp; the recorded ones are from the machine the reviews ran
on.

`RUSTUP_TOOLCHAIN=nightly-2026-08-14` throughout, as the workspace pins.

Give every checkout its own target directory: run these tools without
`CARGO_TARGET_DIR` set, or set one per checkout. Two checkouts of this
workspace built into one target directory share artifacts, and the one
whose files are older than the last build in the other runs that other's
code without rebuilding — `cargo nextest list` in a checkout of `649b002`
listed this PR's round-5 tests (2026-12-28, caught because a test that did
not exist there was printed).
