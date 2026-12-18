#!/bin/bash
set -euo pipefail

usage() {
  printf 'usage: release.sh <tag> [--engine <Chromium.app>] [--notes-file <file>] [--dry-run]\n'
  printf 'Set ARARAT_SIGNING_IDENTITY, ARARAT_NOTARY_KEY (App Store Connect API key file), ARARAT_NOTARY_KEY_ID and ARARAT_NOTARY_ISSUER.\n'
  printf 'Set ARARAT_ED_PUBLIC_KEY and, except for --dry-run, ARARAT_ED_KEY_FILE.\n'
}
die() { printf 'release: %s\n' "$*" >&2; exit 1; }

[[ "${1:-}" == -h || "${1:-}" == --help ]] && { usage; exit 0; }
[[ $# -ge 1 ]] || { usage >&2; exit 2; }
tag="$1"
shift

scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
. "$scripts/release-version.sh"
. "$scripts/configure-updates.sh"
# The devshell's DEVELOPER_DIR names nix's apple-sdk, where /usr/bin/git and codesign find no tools.
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
unset SDKROOT
parse_release_tag "$tag" || die "expected vX.Y.Z or vX.Y.Z-preview.N"
set_release_identity

engine="$HOME/chromium-build/src/out/Ararat/Chromium.app"
extra_notes=""
dry_run=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --engine)
      [[ -n "${2:-}" && "$2" != -* ]] || die "--engine requires a path to Chromium.app"
      engine="$2"
      shift 2
      ;;
    --notes-file)
      [[ -n "${2:-}" && -f "$2" && -r "$2" ]] || die "--notes-file requires a readable file"
      extra_notes="$(cat -- "$2")" || die "could not read release notes: $2"
      shift 2
      ;;
    --dry-run)
      dry_run=1
      shift
      ;;
    *) usage >&2; exit 2 ;;
  esac
done

release_flag=--latest
[[ "$release_channel" != preview ]] || release_flag=--prerelease
printf -v notes '%s channel. Unzip the download and move `%s.app` to Applications. This build is signed with Developer ID and notarized by Apple.\n' "$channel_name" "$app_name"
if [[ -n "$extra_notes" ]]; then
  printf -v notes '%s\n%s\n' "$notes" "$extra_notes"
fi
if [[ "$dry_run" == 1 ]]; then
  printf 'App: %s.app\nBundle ID: %s\nZip: %s\nRelease: %s %s (%s)\n%s' \
    "$app_name" "$bundle_id" "$archive_name" "$app_name" "$release_version" "$release_flag" "$notes"
fi

[[ -n "${ARARAT_SIGNING_IDENTITY:-}" ]] || die "set ARARAT_SIGNING_IDENTITY to the Developer ID Application identity"
[[ -f "${ARARAT_NOTARY_KEY:-}" && -r "$ARARAT_NOTARY_KEY" ]] || die "set ARARAT_NOTARY_KEY to the App Store Connect API key file"
[[ -n "${ARARAT_NOTARY_KEY_ID:-}" && -n "${ARARAT_NOTARY_ISSUER:-}" ]] || die "set ARARAT_NOTARY_KEY_ID and ARARAT_NOTARY_ISSUER"
notarize=("$scripts/notarize.sh" --key "$ARARAT_NOTARY_KEY" --key-id "$ARARAT_NOTARY_KEY_ID" --issuer "$ARARAT_NOTARY_ISSUER")
engine="$(cd -- "$engine" && pwd -P)" || die "engine app directory does not exist"
[[ -d "$engine/Contents/MacOS" ]] || die "no engine app: $engine"
[[ "${!feed_variable-$release_feed}" == "$release_feed" ]] || die "$feed_variable must be $release_feed"
unset ARARAT_FEED_URL ARARAT_PREVIEW_FEED_URL
export "$feed_variable=$release_feed"
check_release_keys "$release_feed" "$dry_run"
cd -- "$scripts/../.."

changes="$(git status --porcelain --untracked-files=normal)"
[[ -z "$changes" ]] || die "use a clean checkout (including untracked files)"
release_branch=main
[[ "$release_channel" != preview ]] || release_branch=develop
git fetch --no-tags origin "refs/heads/$release_branch:refs/remotes/origin/$release_branch"
head="$(git rev-parse --verify HEAD)"
[[ "$head" == "$(git rev-parse --verify "refs/remotes/origin/$release_branch")" ]] ||
  die "HEAD must match origin/$release_branch for a $release_channel tag"

require_new_tag() {
  local status
  if git ls-remote --exit-code --refs --tags origin "refs/tags/$tag" >/dev/null; then
    die "remote tag already exists: $tag"
  else
    status=$?
    [[ "$status" == 2 ]] || die "could not check remote tag: $tag"
  fi
}
require_new_tag
repo="$(gh repo view "$(git remote get-url origin)" --json nameWithOwner --jq .nameWithOwner)"
[[ "$repo" == "$release_repo" ]] || die "expected origin to be $release_repo"

ARARAT_BUILD_VERSION="$(date -u +%Y%m%d%H%M)"
export ARARAT_BUILD_VERSION
nix develop ./nix --no-update-lock-file -c "$scripts/build-core.sh"
(cd macos && swift build -c release)
[[ "$(git rev-parse --verify HEAD)" == "$head" ]] || die "HEAD changed during the build"

mkdir -p -- "$PWD/.scratch"
out="$(mktemp -d "$PWD/.scratch/ararat-release.XXXXXX")"
source_archive="$out/Ararat-source.tar.xz"
zip="$out/$archive_name"
ARARAT_VERSION="$release_version" \
  ARARAT_CORRESPONDING_SOURCE_URL="https://github.com/$repo/releases/download/$tag/${source_archive##*/}" \
  "$scripts/bundle-app.sh" --release "$engine" "$out"
notarize+=("$out/$app_name.app")
if [[ "$dry_run" == 1 ]]; then
  printf '%q ' "${notarize[@]}"
  printf '\n'
else
  "${notarize[@]}"
fi
ditto -c -k --keepParent "$out/$app_name.app" "$zip"

publish=(gh release create "$tag" "$zip" "$source_archive" "$source_archive.sha256"
  --repo "$repo" --target "$head" --title "$app_name $release_version" "$release_flag" --notes "$notes")
if [[ "$dry_run" == 1 ]]; then
  printf '%q ' "${publish[@]}"
  printf '\n'
  printf '%q %q (feed %s)\n' "$scripts/publish-feed.sh" "$tag" "$release_feed"
else
  require_new_tag
  "${publish[@]}"
  if ! "$scripts/publish-feed.sh" "$tag"; then
    printf '%s is published, but its feed is not confirmed. Retry with\n%q %q\n' \
      "$tag" "$scripts/publish-feed.sh" "$tag" >&2
    exit 1
  fi
fi
printf 'Release files: %s\n' "$out"
