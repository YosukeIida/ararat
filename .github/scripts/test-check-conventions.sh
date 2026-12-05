#!/bin/sh
set -eu

check="$(cd "$(dirname "$0")" && pwd)/check-conventions.py"
repo="$(mktemp -d "${TMPDIR:-/tmp}/check-conventions.XXXXXX")"
trap 'rm -rf -- "$repo"' EXIT

git -C "$repo" init -q
mkdir -p "$repo/docs/reviews" "$repo/engine/patches/ararat" "$repo/macos/scripts" "$repo/third_party/x"
printf '# Notes\n' > "$repo/docs/notes.md"
printf '# メモ\n' > "$repo/docs/notes.ja.md"
printf '# Handover\n' > "$repo/docs/HANDOVER.md"
printf '# Review\n' > "$repo/docs/reviews/2026-10-31-x-codex.md"
printf '// Labels the profile.\nlet name = "日本語"\n' > "$repo/a.swift"
printf '+#include "ararat/core/ararat_hooks.h"\n' > "$repo/engine/patches/ararat/hook.patch"
printf 'cp -- "$package_dir/../third_party/x/LICENSE" "$app"\n' > "$repo/macos/scripts/bundle-app.sh"
printf 'License\n' > "$repo/third_party/x/LICENSE"
git -C "$repo" add -A
uv run --no-project python "$check" "$repo"

printf '# More\n' > "$repo/docs/more.md"
printf '// 名前を付ける\n' >> "$repo/a.swift"
printf '+#import "ararat/core/ararat_window_host.h"\n' > "$repo/engine/patches/ararat/0001-host.patch"
printf 'Notice\n' > "$repo/third_party/x/NOTICE"
git -C "$repo" add -A
if output=$(uv run --no-project python "$check" "$repo" 2>&1); then
  echo 'Expected the convention violations to fail the check' >&2
  exit 1
fi
for line in \
  'docs/more.md: no Japanese translation docs/more.ja.md' \
  'a.swift:3: Japanese outside a string literal; write comments in English' \
  'engine/patches/ararat/0001-host.patch: engine/patches/series sets the order; drop the number prefix' \
  'engine/patches/ararat/0001-host.patch:1: Chrome files include only ararat/core/ararat_hooks.h' \
  'third_party/x/NOTICE: macos/scripts/bundle-app.sh does not copy it into the app'; do
  printf '%s\n' "$output" | grep -qxF "$line"
done
