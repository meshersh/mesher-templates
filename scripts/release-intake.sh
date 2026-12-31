#!/usr/bin/env bash
# Prints the path of the intake's built command, copied to dist/<name>.wasm
# with its checksum next to it (dist/<name>.wasm.sha256), after checking that
# the tag (the first argument, such as intake-v0.1.0) matches the version in
# intake/Cargo.toml. The intake's name is its package name, which its manifest
# also takes. Run it after the wasm32-wasip1 release build of intake/.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
tag="${1:?usage: release-intake.sh <tag>}"

field() { sed -n "s/^$1 *= *\"\\([^\"]*\\)\".*/\\1/p" intake/Cargo.toml | head -n1; }
name="$(field name)"
version="$(field version)"
if [ "$tag" != "intake-v$version" ]; then
  echo "tag $tag does not match intake/Cargo.toml version $version: tag intake-v$version" >&2
  exit 1
fi

built="${CARGO_TARGET_DIR:-intake/target}/wasm32-wasip1/release/$name.wasm"
mkdir -p dist
cp "$built" "dist/$name.wasm"
(cd dist && sha256sum "$name.wasm" > "$name.wasm.sha256")
echo "dist/$name.wasm"
