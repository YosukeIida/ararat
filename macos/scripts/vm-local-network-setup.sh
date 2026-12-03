#!/bin/bash
set -euo pipefail

console_user=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser' | /usr/bin/awk '$1 == "Name" && $2 == ":" { print $3 }')
if [[ $# != 1 || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ||
      "$console_user" != $(id -un) ]]; then
  echo 'Run in the test guest console: bash vm-local-network-setup.sh /path/to/Ararat.app' >&2
  exit 2
fi
app=$1
/usr/bin/codesign --verify "$app"
identity=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Contents/Info.plist")
if [[ "$identity" != net.iodine2.ararat ]]; then
  echo "Expected the dev test bundle net.iodine2.ararat, got $identity." >&2
  exit 2
fi
helper='/Applications/Ararat VM Local Network Setup.app'
if [[ ! -d "$helper" ]]; then
  echo "Install the signed VM Local Network helper at $helper." >&2
  exit 1
fi
/usr/bin/codesign --verify --strict -R='identifier "net.iodine2.ararat.vm-local-network-setup"' "$helper"
gateway=$(/sbin/route -n get default | awk '/gateway:/{print $2}')
[[ -n "$gateway" ]]
scratch=$(mktemp -d "${TMPDIR%/}/ararat-local-network.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/home"

cdhash=$(/usr/bin/codesign -dvvv "$app" 2>&1 | /usr/bin/sed -n 's/^CDHash=\([0-9a-f]\{40\}\)$/\1/p')
[[ -n "$cdhash" ]] || { echo 'Could not read the staged Ararat CDHash.' >&2; exit 1; }
state="$HOME/Library/Application Support/Ararat VM Checks/Local Network"
: > "$scratch/result"
: > "$scratch/error"
/usr/bin/open -n -W -a "$helper" --stdout "$scratch/result" --stderr "$scratch/error" \
  --args "$app" "$scratch" "http://$gateway:65534/"
if [[ $(<"$scratch/result") != denied ]]; then
  /bin/cat "$scratch/error" >&2
  echo 'Local Network setup was not recorded.' >&2
  exit 1
fi
/bin/mkdir -p "$state"
/usr/bin/touch "$state/$cdhash"
printf 'Recorded Local Network setup for CDHash %s\n' "$cdhash"
