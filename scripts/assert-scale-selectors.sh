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
# passing test — it is an empty one.
#
# The guard asserts EXACTLY what CI runs:
#   - each tier is selected with --exact and must resolve to exactly 1 test
#     (a bare substring `scale_100` also matches scale_1000/scale_10000/
#     scenario_scale_100_and_1000_converge — the first CI run of this job
#     ground through the 1000-user full mesh inside the "100-user" step);
#   - the fast non-ignored selector resolves to >= 1 test.
#
# NOTE: --ignored must come AFTER the `--` separator — it is a test-binary
# flag, not a cargo flag. Before `--` it is a cargo argument error, which
# `|| true` would have swallowed.
#
# Usage: scripts/assert-scale-selectors.sh   (exits non-zero on drift)

set -euo pipefail

cd "$(dirname "$0")/.."

# CI's tiers. (scale_10000 exists but is local-only: ~68 GB resident.)
TIERS=(
  scale_100
  scale_1000
  scale_2000
  lossy_mesh_reports_missing_fraction
)

status=0

for name in "${TIERS[@]}"; do
  list=$(cargo test -p cliffy-loadtest --release --test scale "$name" -- --exact --ignored --list 2>/dev/null | grep -c ": test$" || true)
  if [ "${list:-0}" -ne 1 ]; then
    echo "SELECTOR DRIFT: 'scale $name -- --exact --ignored' resolves to ${list:-0} tests (expected exactly 1)" >&2
    status=1
  else
    echo "ok: '$name -- --exact --ignored' matches exactly 1 test"
  fi
done

list=$(cargo test -p cliffy-loadtest --release --test scale -- --list 2>/dev/null | grep -c ": test$" || true)
if [ "${list:-0}" -lt 1 ]; then
  echo "VACUOUS SELECTOR: 'scale -- (non-ignored)' matches 0 tests" >&2
  status=1
else
  echo "ok: 'scale -- (non-ignored)' matches $list test(s)"
fi

if [ "$status" -ne 0 ]; then
  echo "Scale-test selector drift — CI would run the wrong tests or none." >&2
  exit 1
fi
echo "all scale selectors resolve to exactly the tests CI runs"
