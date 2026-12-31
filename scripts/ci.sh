#!/usr/bin/env bash
# Runs the checks CI runs, for the connector at the root, every crate under
# examples/ and the intake under intake/:
#
#   scripts/ci.sh [fmt|clippy|test|build|licenses|catalog]...
#                                       (no job: all but licenses and catalog)
#
# fmt: cargo fmt --check. clippy: on the host and on the crate's wasm target,
# warnings are errors. test: cargo test on the host. build: the release build
# for that target, which for a connector also checks manifest.json
# (mesher_sdk::manifest! fails the build on a broken manifest). Connectors
# are wasm32-wasip2 components; an intake (a crate on mesher-intake-sdk) is
# a wasm32-wasip1 command. Every crate shares one target directory.
# licenses: every dependency has a licence deny.toml allows (cargo deny
# check licenses; needs cargo install --locked cargo-deny).
# catalog: every manifest, workflow package and intake passes the
# mesher-connectors catalog builders (scripts/check-catalog.mjs), then that
# script's tests (test/). Needs node 22 and a mesher-connectors checkout,
# MESHER_CONNECTORS_DIR or ../mesher-connectors.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

crates=(.)
for manifest in examples/*/Cargo.toml intake/Cargo.toml; do
  [ -f "$manifest" ] && crates+=("$(dirname "$manifest")")
done

# target <crate>: the wasm target it builds for.
target() {
  if grep -q '^mesher-intake-sdk' "$1/Cargo.toml"; then echo wasm32-wasip1; else echo wasm32-wasip2; fi
}

# each <subcommand> [args...]: runs it for every crate; {target} in args is
# the crate's wasm target.
each() {
  local command="$1" crate
  shift
  for crate in "${crates[@]}"; do
    local args=("${@//\{target\}/$(target "$crate")}")
    echo "== $crate: cargo $command ${args[*]}" >&2
    cargo "$command" --manifest-path "$crate/Cargo.toml" "${args[@]}"
  done
}

job() {
  case "$1" in
    fmt) each fmt --check ;;
    clippy)
      each clippy --locked --all-targets -- -D warnings
      each clippy --locked --target '{target}' -- -D warnings
      ;;
    test) each test --locked ;;
    build) each build --locked --release --target '{target}' ;;
    licenses) each deny --locked check licenses ;;
    catalog)
      node scripts/check-catalog.mjs
      node --test test/*.test.mjs
      ;;
    *) echo "unknown job $1: use fmt, clippy, test, build, licenses or catalog" >&2; exit 2 ;;
  esac
}

[ $# -gt 0 ] || set -- fmt clippy test build
for name in "$@"; do job "$name"; done
