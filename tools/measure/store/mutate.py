"""Mutation check of the in-tree store model (`storage::tests::the_log_keeps_its_invariants_under_random_use`).

    tools/measure/store/mutate.py <checkout>

Each mutant patches one rule of the log's contract and must fail the model
test, the dedicated pins, or both; a mutant that survives both is listed.
The method is the round-5 review's (`mutation.py`), with mutants written
against this source. The checkout's working files are what is tested.
"""

import os
import shutil
import subprocess as sp
import sys
from pathlib import Path

FILES = (
    "cliffy-protocols/src/storage.rs",
    "cliffy-protocols/src/vector_clock.rs",
    "cliffy-protocols/src/delta.rs",
)
STORE, CLOCK = FILES[0], FILES[1]
MODEL = "the_log_keeps_its_invariants_under_random_use"
MUTANTS = [
    ("control", None, None, None),
    ("tick-in-step", STORE,
     "    if !is_one_tick(delta) {\n        return Err(DeltaApplyError::NotOneTick);",
     "    if false {\n        return Err(DeltaApplyError::NotOneTick);"),
    # Equivalent through the public API: the shape is checked again by `step`
    # after a replay that cannot fail on a log the store's own methods built.
    ("tick-preflight", STORE,
     "        if !is_one_tick(&delta) {\n            return Err(DeltaApplyError::NotOneTick);\n        }",
     "        if false && !is_one_tick(&delta) {\n            return Err(DeltaApplyError::NotOneTick);\n        }"),
    ("covered", STORE,
     "    if is_covered(&delta.to_clock, clock) {", "    if false {"),
    ("prerequisite", STORE,
     "    if !delta.from_clock.at_or_before(clock) {", "    if false {"),
    ("checkpoint", STORE,
     "        if !self.is_checkpoint(state, clock)? {", "        if false {"),
    ("checkpoint-origin", STORE,
     "        let Some(base) = self.snapshots.last() else {",
     "        let Some(base) = self.snapshots.first() else {"),
    ("value-unchecked", STORE,
     "            if current == *state && current_clock == *clock {",
     "            if current_clock == *clock {"),
    ("finite", STORE, "        if !all_finite(state) {", "        if false {"),
    ("retention", STORE,
     "self.config.max_snapshots.max(1)", "self.config.max_snapshots"),
    ("structural-eq", CLOCK,
     "        self.same_ticks(other)\n    }\n}\n\nimpl Eq for VectorClock {}",
     "        self.clocks == other.clocks\n    }\n}\n\nimpl Eq for VectorClock {}"),
    ("auto-compact-threshold", STORE,
     "            && self.operations.len() >= self.config.max_operations_before_compact",
     "            && self.operations.len() > self.config.max_operations_before_compact"),
    ("append-does-not-share-step", STORE,
     "        if !step(&mut next, &mut clock, &delta)? {",
     "        if step(&mut next, &mut clock, &delta).is_err() {"),
]


def main():
    source = Path(sys.argv[1]).resolve()
    out = Path(os.environ.get("CARGO_TARGET_DIR", "/tmp")) / "cliffy-store-mutation"
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    env = dict(os.environ, CARGO_BUILD_JOBS=os.environ.get("CARGO_BUILD_JOBS", "12"),
               CARGO_TARGET_DIR=str((out / "target").resolve()))

    def run(tree, name, args):
        with (out / f"{name}.log").open("w") as log:
            return sp.call(["cargo", "test", "--offline", "-p", "cliffy-protocols", "--lib", *args],
                           cwd=tree, env=env, stdout=log, stderr=sp.STDOUT)

    rows = []
    for name, path, old, new in MUTANTS:
        tree = out / name / "tree"
        sp.run(["git", "clone", "-q", "--no-hardlinks", str(source), str(tree)], check=True)
        for f in FILES:  # a clone takes the committed head: bring the working files
            shutil.copy(source / f, tree / f)
        assert "is_checkpoint" in (tree / STORE).read_text(), "not the tree under test"
        if path:
            text = (tree / path).read_text()
            assert old in text, f"{name}: pattern not found"
            (tree / path).write_text(text.replace(old, new))
            (out / name / "mutant.diff").write_bytes(sp.check_output(["git", "diff"], cwd=tree))
        model = run(tree, f"{name}.model", [MODEL])
        pins = run(tree, f"{name}.pins", ["--", "--skip", MODEL])
        verdict = "KILLED" if model or pins else "SURVIVED"
        rows.append((name, model, pins, verdict))
        print(f"{name:28} model rc={model:3}  pins rc={pins:3}  {verdict}", flush=True)
    head = sp.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip()
    (out / "summary.txt").write_text(
        f"tree {source} at {head}\n"
        + "".join(f"{a:28} model rc={b:3} pins rc={c:3} {d}\n" for a, b, c, d in rows))
    print(out / "summary.txt")


if __name__ == "__main__":
    main()
