#!/usr/bin/env bash
# Build and run one probe against a checkout of this repository.
#
#   tools/measure/history/run.sh <checkout> <probe.rs>
#
# The probe is the `main.rs` of a throwaway crate whose `cliffy-*` dependencies
# are the checkout's crates and whose `Cargo.lock` is the checkout's, so the
# dependencies are those of that revision. Stdout is the probe's; the head SHA
# of the checkout goes to stderr first.
set -eu
checkout=$(realpath "$1")
probe=$(realpath "$2")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/src"
cp "$probe" "$work/src/main.rs"
cp "$checkout/Cargo.lock" "$work/Cargo.lock"
git -C "$checkout" status --porcelain >&2
git -C "$checkout" rev-parse HEAD >&2
{
  printf '[package]\nname="probe"\nversion="0.0.0"\nedition="2024"\n[features]\nhead=[]\n[dependencies]\nuuid="1"\nserde_json="1"\n'
  for crate in cliffy-core cliffy-protocols cliffy-test cliffy-wasm cliffy-alive; do
    printf '%s={path="%s/%s"}\n' "$crate" "$checkout" "$crate"
  done
} > "$work/Cargo.toml"
cd "$checkout"
cargo run --offline --manifest-path "$work/Cargo.toml"
