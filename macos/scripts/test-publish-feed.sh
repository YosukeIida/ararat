#!/bin/bash
set -euo pipefail
scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
generator="${1:-$scripts/../.build/artifacts/sparkle/Sparkle/bin/generate_appcast}"
[[ -x "$generator" ]] || { echo 'Pass the path to generate_appcast or resolve Sparkle' >&2; exit 1; }
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
unset SDKROOT ARARAT_ED_KEY_FILE ARARAT_ED_PUBLIC_KEY ARARAT_FEED_URL ARARAT_PREVIEW_FEED_URL
scratch="$(mktemp -d "${TMPDIR:-/tmp}/test-publish-feed.XXXXXX")"
scratch="$(cd "$scratch" && pwd)"
trap 'echo "Failed at line $LINENO" >&2; tail -8 "$scratch/log" | grep -vF -f "$scratch/key" -f "$scratch/other" >&2' ERR
trap 'rm -rf -- "$scratch"' EXIT
export scratch ARARAT_SIGNING_IDENTITY=fixture
export ARARAT_NOTARY_KEY="$scratch/notary.p8" ARARAT_NOTARY_KEY_ID=id ARARAT_NOTARY_ISSUER=issuer
touch "$ARARAT_NOTARY_KEY"
repo="$scratch/repo"
bin="$repo/macos/scripts"
tools="$repo/macos/.build/artifacts/sparkle/Sparkle/bin"
mkdir -p "$bin" "$tools" "$scratch/engine/Contents/MacOS" "$scratch/live" "$scratch/bin"
cp "$scripts"/{release,release-version,configure-updates,publish-feed,make-appcast,minimum-macos}.sh "$bin/"
cp "$scripts/../Package.swift" "$repo/macos/"
git init -q "$repo"
git -C "$repo" worktree add -q --orphan -b second "$scratch/other tree"
export REAL_GIT
REAL_GIT="$(command -v git)"
export GENERATOR="$generator"
cat > "$tools/generate_appcast" <<'STUB'
#!/bin/bash
echo "$*" >> "$scratch/calls"
exec "$GENERATOR" "$@"
STUB
cat > "$scratch/bin/git" <<'STUB'
#!/bin/bash
case "$1" in
  -C) [[ "$3" == worktree && ! -e "$scratch/no-list" ]] || exit 1
      exec "$REAL_GIT" "$@" ;;
  status|fetch) ;;
  rev-parse|remote) echo fixture ;;
  ls-remote) exit 2 ;;
  *) exit 1 ;;
esac
STUB
cat > "$scratch/bin/gh" <<'STUB'
#!/bin/bash
set -eu
echo "$*" >> "$scratch/calls"
case "$*" in
  'repo view fixture --json nameWithOwner --jq .nameWithOwner') echo YosukeIida/ararat ;;
  'release create v1.2.3 '*)
    [[ -s "$4" && "$*" == *' --latest '* ]]
    touch "$scratch/published" ;;
  'api repos/YosukeIida/ararat/releases/latest --jq .tag_name')
    if [[ -e "$scratch/wrong-latest" ]]; then echo update-feed; else echo v1.2.3; fi ;;
  'api --paginate repos/YosukeIida/ararat/releases --jq '*)
    [[ ! -e "$scratch/offline" ]] || exit 1
    [[ -d "$scratch/created" ]] || exit 0
    for file in stable.xml preview.xml; do
      if [[ -s "$scratch/live/$file" ]]; then echo "$file uploaded"
      elif [[ -e "$scratch/live/$file" ]]; then echo "$file starter"; fi
    done | jq -Rn '[{tag_name:"update-feed",assets:[inputs | split(" ") | {name:.[0],state:.[1]}]}]' | jq -r "$5" ;;
  'release create update-feed --repo YosukeIida/ararat --prerelease --latest=false '*)
    mkdir "$scratch/created" ;;
  'release download update-feed --repo YosukeIida/ararat --pattern '*.xml' --dir '*)
    cp "$scratch/live/$7" "$9/" ;;
  'release upload update-feed '*' --repo YosukeIida/ararat --clobber')
    [[ $# == 7 && -d "$scratch/created" ]]
    target="$scratch/live/${4##*/}"
    rm -f "$target"
    [[ ! -e "$scratch/fail" ]] || { echo 'Upload failed' >&2; exit 1; }
    cp "$4" "$target"
    if [[ -e "$scratch/change-latest" ]]; then touch "$scratch/wrong-latest"; fi ;;
  *) touch "$scratch/unexpected"; exit 1 ;;
esac
STUB
cat > "$scratch/bin/curl" <<'STUB'
#!/bin/bash
set -eu
echo "$*" >> "$scratch/calls"
[[ "$7" == "https://github.com/YosukeIida/ararat/releases/download/$VERSION/${6##*/}" ]]
[[ "$VERSION" != v1.2.3 || -e "$scratch/published" ]] || { echo 'ZIP requested before publication' >&2; exit 1; }
[[ ! -e "$scratch/no-zip" ]] || exit 22
cp "$scratch/archive.zip" "$6"
STUB
cat > "$scratch/bin/nix" <<'STUB'
#!/bin/bash
touch "$scratch/built"
STUB
cat > "$scratch/bin/swift" <<'STUB'
#!/bin/bash
echo "$*" >> "$scratch/calls"
[[ "$1" != build ]] || exit 0
exec /usr/bin/swift "$@"
STUB
cat > "$bin/bundle-app.sh" <<'STUB'
#!/bin/bash
set -eu
if [[ "$ARARAT_VERSION" == 1.2.3 ]]; then
  [[ -z "${ARARAT_PREVIEW_FEED_URL+x}" && "$ARARAT_FEED_URL" == https://github.com/YosukeIida/ararat/releases/download/update-feed/stable.xml ]]
  cp -R "$scratch/Ararat.app" "$3/"
else
  [[ -z "${ARARAT_FEED_URL+x}" && "$ARARAT_PREVIEW_FEED_URL" == https://github.com/YosukeIida/ararat/releases/download/update-feed/preview.xml ]]
  mkdir "$3/Ararat Preview.app"
fi
STUB
cp "$scratch/bin/nix" "$bin/notarize.sh"
chmod +x "$bin/notarize.sh"
chmod +x "$scratch/bin/"* "$bin/bundle-app.sh" "$tools/generate_appcast"
export PATH="$scratch/bin:$PATH"
swift - "$scratch" <<'SWIFT'
import Foundation
import CryptoKit
for name in ["key", "other"] {
    let key = Curve25519.Signing.PrivateKey()
    let base = URL(fileURLWithPath: CommandLine.arguments[1])
    try key.rawRepresentation.base64EncodedData().write(to: base.appendingPathComponent(name))
    try key.publicKey.rawRepresentation.base64EncodedData().write(to: base.appendingPathComponent(name + ".pub"))
}
SWIFT
expect_failure() {
  if "$@" >> "$scratch/log" 2>&1; then echo "Unexpected success at line ${BASH_LINENO[0]}: $1" >&2; exit 1; fi
}
release=("$bin/release.sh" v1.2.3-preview.1 --engine "$scratch/engine")
expect_failure env ARARAT_ED_KEY_FILE="$scratch/key" "${release[@]}" --dry-run
grep -Fq 'set ARARAT_ED_PUBLIC_KEY' "$scratch/log"
ARARAT_ED_PUBLIC_KEY="$(cat "$scratch/key.pub")"
export ARARAT_ED_PUBLIC_KEY
expect_failure "${release[@]}"
export ARARAT_ED_KEY_FILE="$scratch/other"
expect_failure "${release[@]}"
cp "$scratch/key" "$repo/internal"
ln -s "$repo/internal" "$scratch/link"
expect_failure env ARARAT_ED_KEY_FILE="$scratch/link" "${release[@]}"
cp "$scratch/key" "$scratch/other tree/internal"
expect_failure env ARARAT_ED_KEY_FILE="$scratch/other tree/internal" "${release[@]}"
touch "$scratch/no-list"
expect_failure env ARARAT_ED_KEY_FILE="$scratch/key" "${release[@]}"
rm "$scratch/no-list"
unset ARARAT_ED_KEY_FILE
expect_failure env ARARAT_PREVIEW_FEED_URL=https://wrong.example "${release[@]}" --dry-run
[[ ! -e "$scratch/built" ]] || { echo 'Build started with invalid feed inputs' >&2; exit 1; }
"${release[@]}" --dry-run >> "$scratch/log" 2>&1
grep -q 'publish-feed.sh v1.2.3-preview.1' "$scratch/log"
if grep -q '^release ' "$scratch/calls"; then exit 1; fi

export ARARAT_ED_KEY_FILE="$scratch/key"
fixture() {
  export VERSION="$1"
  local name=Ararat id=net.iodine2.ararat channel=stable
  if [[ "$1" == *-preview.* ]]; then name='Ararat Preview'; id+=.preview; channel=preview; fi
  local app="$scratch/$name.app" plist="$scratch/$name.app/Contents/Info.plist"
  mkdir -p "$app/Contents"
  plutil -create xml1 "$plist"
  plutil -insert CFBundleIdentifier -string "$id" "$plist"
  plutil -insert CFBundleVersion -string "$2" "$plist"
  plutil -insert CFBundleShortVersionString -string "${1#v}" "$plist"
  plutil -insert LSMinimumSystemVersion -string 15.0 "$plist"
  plutil -insert SUFeedURL -string "https://github.com/YosukeIida/ararat/releases/download/update-feed/$channel.xml" "$plist"
  plutil -insert SUPublicEDKey -string "$ARARAT_ED_PUBLIC_KEY" "$plist"
  plutil -insert SURequireSignedFeed -bool true "$plist"
  [[ "$channel" != preview ]] || plutil -insert AraratUpdateChannel -string preview "$plist"
  if [[ -n "${3:-}" ]]; then plutil -replace "$3" -string "$4" "$plist"; fi
  ditto -c -k --keepParent "$app" "$scratch/archive.zip"
}
publish="$bin/publish-feed.sh"
touch "$scratch/published"
for field in SUPublicEDKey CFBundleIdentifier CFBundleShortVersionString SUFeedURL; do
  case "$field" in
    SUPublicEDKey) wrong="$(cat "$scratch/other.pub")" ;;
    CFBundleIdentifier) wrong=net.iodine2.ararat.preview ;;
    CFBundleShortVersionString) wrong=1.2.2 ;;
    SUFeedURL) wrong=https://wrong.example/stable.xml ;;
  esac
  fixture v1.2.3 200 "$field" "$wrong"
  if "$publish" "$VERSION" >> "$scratch/log" 2>&1; then echo "Accepted wrong $field" >&2; exit 1; fi
  tail -1 "$scratch/log" | grep -Fq 'unexpected update configuration' || { echo "Missed $field mismatch" >&2; exit 1; }
done
fixture v1.2.3 200
touch "$scratch/offline"
expect_failure "$publish" "$VERSION"
[[ ! -d "$scratch/created" ]]
rm "$scratch/offline" "$scratch/published"
touch "$scratch/fail"
expect_failure "$bin/release.sh" "$VERSION" --engine "$scratch/engine"
[[ -e "$scratch/published" ]]
grep -Fxq 'Upload failed' "$scratch/log"
grep -Fq "$VERSION is published, but its feed is not confirmed." "$scratch/log"
grep -Fxq "$(printf '%q %q' "$bin/publish-feed.sh" "$VERSION")" "$scratch/log"
rm "$scratch/fail"
stable="$scratch/live/stable.xml"
preview="$scratch/live/preview.xml"
touch "$scratch/wrong-latest"
expect_failure "$publish" "$VERSION"
[[ ! -e "$stable" ]]
rm "$scratch/wrong-latest"
touch "$scratch/change-latest"
expect_failure "$publish" "$VERSION"
[[ -s "$stable" ]]
rm "$scratch/change-latest" "$scratch/wrong-latest"
"$publish" "$VERSION" >> "$scratch/log" 2>&1
[[ ! -e "$preview" ]]
grep -Fq 'url="https://github.com/YosukeIida/ararat/releases/download/v1.2.3/Ararat-1.2.3.zip"' "$stable"
grep -q 'sparkle:edSignature=' "$stable"
grep -q '^edSignature: ' "$stable"
cmp "$scratch/live/Ararat.zip" "$scratch/archive.zip"
[[ ! -e "$scratch/live/Ararat-Preview.zip" ]]
cp "$scratch/live/Ararat.zip" "$scratch/saved.zip"
if grep -q '<sparkle:channel>' "$stable"; then exit 1; fi
cp "$stable" "$scratch/saved"
fixture v1.2.4-preview.2 300
"$publish" "$VERSION" >> "$scratch/log" 2>&1
grep -Fq 'url="https://github.com/YosukeIida/ararat/releases/download/v1.2.4-preview.2/Ararat-Preview-1.2.4-preview.2.zip"' "$preview"
grep -Fq '<sparkle:channel>preview</sparkle:channel>' "$preview"
grep -q '^edSignature: ' "$preview"
preview_zip="$scratch/live/Ararat-Preview.zip"
cmp "$preview_zip" "$scratch/archive.zip"
cp "$preview" "$scratch/before"
cp "$preview_zip" "$scratch/before.zip"
fixture v1.2.4-preview.1 100
expect_failure "$publish" "$VERSION"
cmp "$preview" "$scratch/before"
cmp "$preview_zip" "$scratch/before.zip"
fixture v1.2.4-preview.3 400
touch "$scratch/no-zip"
expect_failure "$publish" "$VERSION"
cmp "$preview" "$scratch/before"
cmp "$preview_zip" "$scratch/before.zip"
rm "$scratch/no-zip"
touch "$scratch/fail"
expect_failure "$publish" "$VERSION"
[[ ! -e "$preview_zip" ]]
cmp "$preview" "$scratch/before"
rm "$scratch/fail"
touch "$preview"
"$publish" "$VERSION" >> "$scratch/log" 2>&1
"$publish" "$VERSION" >> "$scratch/log" 2>&1
grep -Fq '<sparkle:version>400</sparkle:version>' "$preview"
cmp "$preview_zip" "$scratch/archive.zip"
cmp "$stable" "$scratch/saved"
cmp "$scratch/live/Ararat.zip" "$scratch/saved.zip"
[[ ! -e "$scratch/unexpected" ]]
if grep -Fq -f "$scratch/key" -f "$scratch/other" "$scratch/log" "$scratch/calls"; then exit 1; fi
