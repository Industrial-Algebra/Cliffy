#!/usr/bin/env bash
# The bit-level differential between two checkouts of this repository — the
# harness behind the CHANGELOG's "bit-level changes" paragraph of #366.
#
#   tools/measure/differential/run.sh <base-checkout> <head-checkout>
#
# `base.rs` runs against the base checkout's crates and `head.rs` against the
# head's (each with its own `Cargo.lock`, so each sees its own amari); each
# prints tagged bit patterns for the same inputs. `check.py` compares them
# and `oracle.py` (exact, in Decimal) is the reference the comparisons are
# read against. Provenance: the round-2 review harness of #366, with the
# oracle as corrected in round 3; the probes are verbatim, measurement code
# and not library code.
set -eu
base=$(realpath "$1")
head=$(realpath "$2")
here=$(cd "$(dirname "$0")" && pwd)
run=$(mktemp -d "${TMPDIR:-/tmp}/cliffy-differential-XXXXXXXX")
echo "$run" >&2
(
  git -C "$base" rev-parse HEAD
  git -C "$head" rev-parse HEAD
  git -C "$head" status --porcelain
  uname -a
  rustc -Vv
  cargo -V
  python3 -V
) > "$run/env"
for side in base head; do
  if [ "$side" = base ]; then checkout=$base; else checkout=$head; fi
  p=$run/$side
  mkdir -p "$p/src"
  cp "$checkout/Cargo.lock" "$p/Cargo.lock"
  cp "$here/$side.rs" "$p/src/main.rs"
  cp "$here/attack-$side.rs" "$p/src/attack.rs"
  {
    printf '[package]\nname="differential-%s"\nversion="0.0.0"\nedition="2021"\n[features]\nbase=[]\nhead=[]\ndefault=["%s"]\n[dependencies]\nuuid="1"\nserde_json="1"\n' "$side" "$side"
    if [ "$side" = head ]; then echo 'amari-core="=0.25.0"'; fi
    for crate in cliffy-core cliffy-protocols cliffy-alive cliffy-test cliffy-wasm; do
      printf '%s={path="%s/%s"}\n' "$crate" "$checkout" "$crate"
    done
  } > "$p/Cargo.toml"
  (cd "$checkout" && cargo run --offline --manifest-path "$p/Cargo.toml") > "$p/out" 2> "$p/err" || { tail -38 "$p/err"; exit 1; }
done
python3 "$here/check.py" "$run" | tee "$run/check"
