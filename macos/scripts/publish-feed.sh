#!/bin/bash
set -euo pipefail

die() { printf 'publish-feed: %s\n' "$*" >&2; exit 1; }
scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
. "$scripts/release-version.sh"
. "$scripts/configure-updates.sh"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
unset SDKROOT
[[ $# == 1 ]] || die "expected one version tag"
parse_release_tag "$1" || die "usage: publish-feed.sh <vX.Y.Z|vX.Y.Z-preview.N>"
tag="$1"
set_release_identity
check_release_keys "$release_feed"

work="$(mktemp -d "${TMPDIR:-/tmp}/publish-feed.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/feed"
zip="$work/feed/$archive_name"
file="$release_channel.xml"
prefix="$download_base/$tag/"
curl --fail --silent --show-error --location --output "$zip" "$prefix$archive_name"
plist="$work/Info.plist"
unzip -p "$zip" "$app_name.app/Contents/Info.plist" > "$plist"
value() { plutil -extract "$1" raw -o - "$plist"; }
build="$(value CFBundleVersion)"
[[ "$build" =~ ^[0-9]+$ ]] || die "invalid CFBundleVersion"
channel=stable
if plutil -extract AraratUpdateChannel raw -o /dev/null "$plist" 2>/dev/null; then
  channel="$(value AraratUpdateChannel)"
fi
[[ "$channel" == "$release_channel" &&
   "$(value CFBundleShortVersionString)" == "$release_version" &&
   "$(value CFBundleIdentifier)" == "$bundle_id" &&
   "$(value SUFeedURL)" == "$release_feed" &&
   "$(value SUPublicEDKey)" == "$ARARAT_ED_PUBLIC_KEY" &&
   "$(value SURequireSignedFeed)" == true ]] || die "unexpected update configuration for $tag"

ARARAT_DOWNLOAD_URL_PREFIX="$prefix" "$scripts/make-appcast.sh" --key-file "$ARARAT_ED_KEY_FILE" \
  "$release_channel" "$build" "$work/feed"
[[ -s "$work/feed/$file" ]] || die "missing $file"

check_latest() {
  [[ "$release_channel" == stable ]] || return 0
  local latest
  latest="$(gh api "repos/$release_repo/releases/latest" --jq .tag_name)"
  [[ "$latest" == "$tag" ]] || die "expected $tag as Latest, got $latest"
}
check_latest
assets="$(gh api --paginate "repos/$release_repo/releases" --jq \
  '.[] | select(.tag_name == "update-feed") | .tag_name, (.assets[] | select(.state == "uploaded") | .name)')"
if [[ -z "$assets" ]]; then
  gh release create update-feed --repo "$release_repo" --prerelease --latest=false --title 'Update feeds' --notes 'Sparkle feeds for Ararat and Ararat Preview.'
elif grep -Fxq "$file" <<< "$assets"; then
  gh release download update-feed --repo "$release_repo" --pattern "$file" --dir "$work"
  /usr/bin/ruby -rrexml/document - "$work/$file" "$build" <<'RUBY'
items = REXML::Document.new(File.read(ARGV[0])).get_elements("rss/channel/item")
abort "No builds in live feed" if items.empty?
items.each do |item|
  version = item.text("sparkle:version")
  abort "Invalid live build" unless version && version.match?(/\A[0-9]+\z/)
  abort "Live build #{version} is newer" if version.to_i > ARGV[1].to_i
end
RUBY
fi
cask_zip="$work/${archive_name/-$release_version/}"
mv -- "$zip" "$cask_zip"
gh release upload update-feed "$cask_zip" --repo "$release_repo" --clobber
gh release upload update-feed "$work/feed/$file" --repo "$release_repo" --clobber
check_latest
