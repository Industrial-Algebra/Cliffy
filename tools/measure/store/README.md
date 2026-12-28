# The store's model, against mutants

`mutate.py` is the round-5 review's method (`mutation.py`, R5.10), with
the mutants written against this source. Each patches one rule of the
log's contract — the one-tick rule, coverage, the prerequisite, the
checkpoint verification and where it starts from, the value comparison,
the finite check, retention, by-value clock equality, the auto-compaction
threshold, append's use of `step` — and must fail the model test or the
dedicated pins. `control` is the unpatched tree: it must survive.

One mutant survives besides the control, and is equivalent through the
public API: `tick-preflight` removes append's check of the shape *before*
the log is replayed, and `step` makes the same check after. On a log the
store's own methods built the replay cannot fail, so the outcome is the
same; the check is kept first for the documented order (review round 5,
R5.11), which no test can observe.

`recorded/`: `c28599c`, the head after round 5's triage. Twelve mutants:
eleven killed — ten by the model and the pins, `tick-in-step` by the pins
alone (the model never builds a malformed log to replay) and
`auto-compact-threshold` by the model alone — and the one equivalent.
