#!/bin/bash
set -euo pipefail

[[ $# == 1 ]] || { echo "usage: $0 <engine-app>" >&2; exit 2; }
scripts="$(cd -- "$(dirname -- "$0")" && pwd)"
package="${scripts%/*}"
scratch="${package%/*}/.scratch"
umask 077
mkdir -p "$scratch"
[[ ! -L "$scratch" ]] || { echo "Expected a worktree-local .scratch directory" >&2; exit 1; }
unset ARARAT_SIGNING_IDENTITY ARARAT_FEED_URL ARARAT_CORRESPONDING_SOURCE_URL ARARAT_ED_PUBLIC_KEY
swift package --package-path "$package" resolve >&2

work="$(mktemp -d "$scratch/update.XXXXXX")"
printf "Preparing %s\n" "$work" >&2
trap 'rm -f -- "$work/private-key"' EXIT
guest="$work/guest"
mkdir -p "$guest/feed"
sdk=$(/usr/bin/xcrun --sdk macosx --show-sdk-path)
/usr/bin/xcrun --sdk macosx swiftc -sdk "$sdk" -parse-as-library -target arm64-apple-macos26.0 -D ARARAT_SPARKLE_VM \
  "$scripts/vm-local-network-helper.swift" -o "$guest/update-alert"
"$guest/update-alert" --self-test
export ARARAT_DOWNLOAD_URL_PREFIX=http://localhost:8765/
export ARARAT_PREVIEW_FEED_URL="${ARARAT_DOWNLOAD_URL_PREFIX}appcast.xml"
ARARAT_ED_PUBLIC_KEY="$(swift - "$work/private-key" <<'SWIFT'
import CryptoKit
import Foundation

let key = Curve25519.Signing.PrivateKey()
try key.rawRepresentation.base64EncodedData().write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
print(key.publicKey.rawRepresentation.base64EncodedString())
SWIFT
)"
export ARARAT_ED_PUBLIC_KEY
for version in 1000 1001; do
  export ARARAT_BUILD_VERSION="$version"
  "$scripts/build-core.sh" >&2
  swift build --package-path "$package" --scratch-path "$scratch/sparkle-build" -Xswiftc -DARARAT_SPARKLE_VM --product Ararat >&2
  ARARAT_VERSION="0.0.1-preview.$((version - 999))" \
    "$scripts/bundle-app.sh" --vm-update "$1" "$work/$version" >&2
  app="$work/$version/Ararat Preview.app"
  plist="$app/Contents/Info.plist"
  [[ $(plutil -extract CFBundleVersion raw -o - "$plist") == "$version" &&
     $(plutil -extract SUPublicEDKey raw -o - "$plist") == "$ARARAT_ED_PUBLIC_KEY" &&
     $(plutil -extract SUFeedURL raw -o - "$plist") == "$ARARAT_PREVIEW_FEED_URL" ]]
  codesign --verify --deep --strict "$app"
done
ditto -c -k --keepParent "$work/1000/Ararat Preview.app" "$guest/installed.zip"
ditto -c -k --keepParent "$app" "$guest/feed/Ararat-Preview-1001.zip"
"$scripts/make-appcast.sh" --key-file "$work/private-key" preview 1001 "$guest/feed" >&2
/usr/bin/ruby -rrexml/document - "$guest/feed/appcast.xml" <<'RUBY'
xml = File.read(ARGV.fetch(0))
items = REXML::Document.new(xml).get_elements("rss/channel/item")
item = items.first
abort "Unexpected VM feed" unless items.size == 1 && item.text("sparkle:channel") == "preview" &&
  item.text("sparkle:version") == "1001" && item.get_elements("enclosure").size == 1 &&
  item.elements["enclosure"].attributes["url"] == "http://localhost:8765/Ararat-Preview-1001.zip" &&
  item.elements["enclosure"].attributes["sparkle:edSignature"] && xml.include?("<!-- sparkle-signatures:")
RUBY
cp "$scripts"/{vm-run-in-console.sh,vm-update-test.sh,vm-update-server.rb,vm-update-stay.rb} "$guest/"
printf "%s\n" "$guest"
