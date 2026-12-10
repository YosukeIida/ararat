#!/bin/bash
set -euo pipefail

if [[ $# != 2 ]]; then
  echo 'Usage: bash build-vm-local-network-helper.sh OUTPUT_DIRECTORY SIGNING_IDENTITY' >&2
  exit 2
fi
source_dir=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
output_dir=$(cd -- "$1" && pwd)
output="$output_dir/Ararat VM Local Network Setup.app"
if [[ -e "$output" || -L "$output" ]]; then
  echo "Choose an output directory without an existing helper: $output" >&2
  exit 1
fi
scratch=$(mktemp -d "$output_dir/.ararat-local-network-helper.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
app="$scratch/Ararat VM Local Network Setup.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>net.iodine2.ararat.vm-local-network-setup</string>
  <key>CFBundleName</key><string>Ararat VM Local Network Setup</string>
  <key>CFBundleExecutable</key><string>AraratVMLocalNetworkSetup</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>2</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
binary="$app/Contents/MacOS/AraratVMLocalNetworkSetup"
export DEVELOPER_DIR="${ARARAT_XCODE_DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
sdk=$(/usr/bin/xcrun --sdk macosx --show-sdk-path)
/usr/bin/xcrun --sdk macosx swiftc -sdk "$sdk" -parse-as-library -target arm64-apple-macos26.0 \
  "$source_dir/vm-local-network-helper.swift" -o "$binary"
"$binary" --self-test
/usr/bin/codesign --force --timestamp=none --sign "$2" "$app"
/usr/bin/codesign --verify --strict "$app"
/bin/mv -n "$app" "$output_dir/"
if [[ -e "$app" ]]; then
  echo "Choose an output directory without an existing helper: $output" >&2
  exit 1
fi
printf '%s\n' "$output"
