#!/bin/bash
set -euo pipefail

vm=${ARARAT_TEST_VM:-}
[[ $# == 1 && $vm =~ ^ararat-[a-z0-9]+(-[a-z0-9]+)*$ && $vm != ararat-base && $vm != ararat-secretary &&
  $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) == 1 ]] || {
  printf 'In the disposable guest, run ARARAT_TEST_VM=ararat-<unit> %s <engine-app>\n' "${0##*/}" >&2
  exit 2
}
command -v uv >/dev/null
scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
umask 077
scratch="$(mktemp -d "${TMPDIR:?}/ararat-update.XXXXXX")"
server=
trap 'if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; fi' EXIT
printf 'Test files and logs are in %s\n' "$scratch"
mkdir -p "$scratch/feed" "$scratch/home"

export ARARAT_PREVIEW_FEED_URL=http://localhost:8765/appcast.xml
ARARAT_ED_PUBLIC_KEY="$(env -u DEVELOPER_DIR -u SDKROOT /usr/bin/swift - "$scratch/private-key" <<'SWIFT'
import CryptoKit
import Foundation

let key = Curve25519.Signing.PrivateKey()
try key.rawRepresentation.base64EncodedData().write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
print(key.publicKey.rawRepresentation.base64EncodedString())
SWIFT
)"
export ARARAT_ED_PUBLIC_KEY
ARARAT_VERSION=0.0.1-preview.1 ARARAT_BUILD_VERSION=1000 "$scripts/bundle-app.sh" "$1" "$scratch/installed"
ARARAT_VERSION=0.0.1-preview.2 ARARAT_BUILD_VERSION=1001 "$scripts/bundle-app.sh" "$1" "$scratch/candidate"
app="$scratch/installed/Ararat Preview.app"
plist="$app/Contents/Info.plist"
[[ "$(plutil -extract CFBundleVersion raw -o - "$plist")" == 1000 ]]

# Stage the update for install on quit so Sparkle does not relaunch Chromium without --use-mock-keychain.
CFFIXED_USER_HOME="$scratch/home" defaults write net.iodine2.ararat.preview SUEnableAutomaticChecks -bool true
CFFIXED_USER_HOME="$scratch/home" defaults write net.iodine2.ararat.preview SUAutomaticallyUpdate -bool true
CFFIXED_USER_HOME="$scratch/home" defaults write net.iodine2.ararat.preview SULastCheckTime -date '2000-01-01 00:00:00 +0000'
ditto -c -k --keepParent "$scratch/candidate/Ararat Preview.app" "$scratch/feed/Ararat-Preview-1001.zip"
CFFIXED_USER_HOME="$scratch/home" "$scripts/make-appcast.sh" --key-file "$scratch/private-key" preview 1001 "$scratch/feed"
rm -- "$scratch/private-key"
grep -q '<sparkle:channel>preview</sparkle:channel>' "$scratch/feed/appcast.xml"

uv run --no-project python -m http.server 8765 --bind 127.0.0.1 --directory "$scratch/feed" > "$scratch/http.log" 2>&1 &
server=$!
for ((i = 0; i < 30; i++)); do
  kill -0 "$server"
  if curl --fail --silent --output /dev/null "$ARARAT_PREVIEW_FEED_URL"; then break; fi
  sleep 1
done
curl --fail --silent --show-error "$ARARAT_PREVIEW_FEED_URL" | cmp - "$scratch/feed/appcast.xml"

cat <<'STEPS'
Wait for Sparkle to download and stage the update in the background.
Then quit with Command-Q to install it without relaunching Ararat.
STEPS
CFFIXED_USER_HOME="$scratch/home" "$app/Contents/MacOS/Ararat" --use-mock-keychain \
  --user-data-dir="$scratch/profile" --ararat-db="$scratch/workspace.sqlite" > "$scratch/browser.log" 2>&1

for ((i = 0; i < 60; i++)); do
  if [[ "$(plutil -extract CFBundleVersion raw -o - "$plist" 2>/dev/null)" == 1001 ]]; then
    codesign --verify --deep --strict "$app"
    grep -q 'GET /Ararat-Preview-1001.zip' "$scratch/http.log"
    printf 'Build 1000 found and installed build 1001.\n'
    exit 0
  fi
  sleep 1
done
printf 'Ararat did not install build 1001. See %s\n' "$scratch" >&2
exit 1
