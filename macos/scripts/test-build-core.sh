#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
macos/scripts/build-core.sh
mkdir -p .scratch
checkout=$(mktemp -d ".scratch/core path.XXXXXX")
trap 'rm -rf -- "$checkout"' EXIT
mkdir -p "$checkout/core" "$checkout/macos/scripts"
cp -R core/Cargo.toml core/Cargo.lock core/ararat-core core/ararat-ffi "$checkout/core/"
cp macos/scripts/build-core.sh "$checkout/macos/scripts/"
CARGO_TARGET_DIR="$PWD/$checkout/elsewhere" "$checkout/macos/scripts/build-core.sh"
test -s "$checkout/core/target/release/libararat_ffi.a"
for file in AraratKit/Generated.swift ararat_ffiFFI/include/ararat_ffiFFI.h ararat_ffiFFI/include/module.modulemap; do
  cmp "macos/Sources/$file" "$checkout/macos/Sources/$file"
done
