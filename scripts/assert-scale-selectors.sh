#!/usr/bin/env bash
# Copyright (C) 2026 Industrial Algebra
# SPDX-License-Identifier: Apache-2.0
#
# Vacuity guard for the scale-test selectors.
#
# RABBIT_HOLE_2026-10-16: CI ran `cargo test -p cliffy-loadtest --release
# scale_100 -- --ignored || true` against a crate with ZERO #[ignore]d
# tests. The selector matched nothing, cargo exited 0, and the job was
# green for nine months. A test selector that matches zero tests is not a
# passing test — it is an empty one. This guard makes that a FAILURE.
#
# Usage: scripts/assert-scale-selectors.sh [toolchain]
# Exits non-zero if any selector resolves to fewer than one test.

set -euo pipefail

cd "$(dirname "$0")/.."

# (test-name-substring, test-binary-flag). NOTE: --ignored must come AFTER
# the `--` separator — it is a test-binary flag, not a cargo flag. Putting it
# before `--` is a cargo argument error, which cargo reports on stderr and
# exits non-zero... and `|| true` would have swallowed exactly that.
SELECTORS=(
  "scale_100|--ignored"
  "scale_1000|--ignored"
  "scale_10000|--ignored"
  "scale|"
)
status=0

for entry in "${SELECTORS[@]}"; do
  name="${entry%%|*}"
  flag="${entry#*|}"
  # shellcheck disable=SC2086  # intentional: flag may be empty
  list=$(cargo test -p cliffy-loadtest --release "$name" -- $flag --list 2>/dev/null | grep -c ": test$" || true)
  sel="$name ${flag:---}"
  if [ "${list:-0}" -lt 1 ]; then
    echo "VACUOUS SELECTOR: 'cargo test -p cliffy-loadtest $sel' matches 0 tests" >&2
    status=1
  else
    echo "ok: '$sel' matches $list test(s)"
  fi
done

if [ "$status" -ne 0 ]; then
  echo "One or more scale-test selectors select nothing — CI would run zero tests and pass." >&2
  exit 1
fi
echo "all scale selectors resolve to real tests"
