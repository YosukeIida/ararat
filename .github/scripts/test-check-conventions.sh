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
printf '%s\n' '+#include "ararat/core/ararat_hooks.h"' \
  '+#include "ararat/core/ararat_profile_access.h"' \
  '+#include "ararat/core/ararat_protected_media_renderer.h"' \
  '+#include "ararat/core/ararat_update_hooks.h"' \
  '+#include "ararat/core/public/AraratEngine.h"' > "$repo/engine/patches/ararat/hook.patch"
branding="$repo/engine/patches/ararat/branding.patch"
printf '%s\n' '--- a/messages_ja.xtb' '+++ b/messages_ja.xtb' '@@ -1 +1 @@' \
  '-<translation id="1">以前</translation>' '+<translation id="2">現在</translation>' > "$branding"
printf 'cp -- "$package_dir/../third_party/x/LICENSE" "$app"\n' > "$repo/macos/scripts/bundle-app.sh"
printf 'License\n' > "$repo/third_party/x/LICENSE"
mkdir -p "$repo/.specify/templates" "$repo/specs/001-demo"
touch "$repo/.specify/templates/spec-template.md" "$repo/specs/001-demo/plan.md" "$repo/specs/001-demo/plan.ja.md"
for agent in .agents .claude; do
  mkdir -p "$repo/$agent/skills/speckit-plan"
  touch "$repo/$agent/skills/speckit-plan/SKILL.md"
done
for path in tasks/task-1.md archive/tasks/task-2.md completed/task-3.md decisions/dec-1.md docs/guides/doc-1.md; do
  mkdir -p "$repo/backlog/$(dirname "$path")"
  touch "$repo/backlog/$path"
done
for project in spec-kit spec-kit-preset-design-diagrams spec-kit-screen-flow; do
  mkdir -p "$repo/third_party/$project"
  touch "$repo/third_party/$project/LICENSE" "$repo/third_party/$project/NOTICE"
done
mkdir -p "$repo/macos/Sources/Kit" "$repo/macos/Tests"
printf '%s\n' 'try store.runReplicaSync(); let id = try syncCredentialDevice(bytes: saved.credentials)' 'try store.initialSyncBackup(); try store.initialSyncPreflight(); try store.prepareReplicaGenesis(); group.deployment()' > "$repo/macos/Sources/Kit/Sync.swift"
printf '%s\n' 'try store.runSyncCycle()' > "$repo/macos/Tests/Legacy.swift"
git -C "$repo" add -A
uv run --no-project python "$check" "$repo"

mkdir -p "$repo/.agents/skills/speckitx-plan" "$repo/.claude/skills/speckit" "$repo/third_party/spec-kit-extra"
touch "$repo/specs/001-demo/spec.md" "$repo/.agents/skills/speckitx-plan/SKILL.md" "$repo/.claude/skills/speckit/SKILL.md"
touch "$repo/third_party/spec-kit-extra/LICENSE" "$repo/third_party/spec-kit/NOTICE.txt"
mkdir -p "$repo/docs/backlog"
touch "$repo/docs/backlog/notes.md"
printf '# More\n' > "$repo/docs/more.md"
printf '// 名前を付ける\n' >> "$repo/a.swift"
printf '# 名前を付ける\n' > "$repo/backlog/docs/guides/check.py"
printf '%s\n' '--- a/browser.cc' '+++ b/browser.cc' '@@ -0,0 +1 @@' '+// コメント' >> "$branding"
printf '+#import "ararat/core/ararat_window_host.h"\n' > "$repo/engine/patches/ararat/0001-host.patch"
printf 'Notice\n' > "$repo/third_party/x/NOTICE"
git -C "$repo" add -A
printf '%s\n' 'try store.runSyncCycle()' 'let old = store.prepareSyncGenesis' 'try run_credential_sync()' 'try device.initialPreview()' 'try channel.confirm(candidate: c)' 'let a = channel.admit' 'try store.syncActive()' 'try syncResetProof()' >> "$repo/macos/Sources/Kit/Sync.swift"
if output=$(uv run --no-project python "$check" "$repo" 2>&1); then
  echo 'Expected the convention violations to fail the check' >&2
  exit 1
fi
for line in \
  'macos/Sources/Kit/Sync.swift:3: legacy sync API runSyncCycle' \
  'macos/Sources/Kit/Sync.swift:4: legacy sync API prepareSyncGenesis' \
  'macos/Sources/Kit/Sync.swift:5: legacy sync API run_credential_sync' \
  'macos/Sources/Kit/Sync.swift:6: legacy sync API initialPreview' \
  'macos/Sources/Kit/Sync.swift:7: legacy sync API confirm' \
  'macos/Sources/Kit/Sync.swift:8: legacy sync API admit' \
  'macos/Sources/Kit/Sync.swift:9: legacy sync API syncActive' \
  'macos/Sources/Kit/Sync.swift:10: legacy sync API syncResetProof' \
  'specs/001-demo/spec.md: no Japanese translation specs/001-demo/spec.ja.md' \
  '.agents/skills/speckitx-plan/SKILL.md: no Japanese translation .agents/skills/speckitx-plan/SKILL.ja.md' \
  '.claude/skills/speckit/SKILL.md: no Japanese translation .claude/skills/speckit/SKILL.ja.md' \
  'third_party/spec-kit-extra/LICENSE: macos/scripts/bundle-app.sh does not copy it into the app' \
  'third_party/spec-kit/NOTICE.txt: macos/scripts/bundle-app.sh does not copy it into the app' \
  'docs/backlog/notes.md: no Japanese translation docs/backlog/notes.ja.md' \
  'docs/more.md: no Japanese translation docs/more.ja.md' \
  'a.swift:3: Japanese outside a string literal; write comments in English' \
  'backlog/docs/guides/check.py:1: Japanese outside a string literal; write comments in English' \
  'engine/patches/ararat/0001-host.patch: engine/patches/series sets the order; drop the number prefix' \
  'engine/patches/ararat/0001-host.patch:1: ararat/core/ararat_window_host.h is not a public Ararat hook or API header' \
  'engine/patches/ararat/branding.patch:9: Japanese outside a string literal; write comments in English' \
  'third_party/x/NOTICE: macos/scripts/bundle-app.sh does not copy it into the app'; do
  printf '%s\n' "$output" | grep -qxF "$line"
done
