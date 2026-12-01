#!/bin/bash
set -euo pipefail

if [[ $# != 1 || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ||
      $(/usr/bin/stat -f %Su /dev/console) != $(id -un) ]]; then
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
gateway=$(/sbin/route -n get default | awk '/gateway:/{print $2}')
[[ -n "$gateway" ]]
scratch=$(mktemp -d "${TMPDIR%/}/ararat-local-network.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/home"

/usr/bin/codesign -dvvv "$app" 2>&1 | grep -E '^(Identifier|CDHash|Signature|Authority)='
echo "In the guest, choose Don't Allow. Verify Ararat is off in Local Network settings, then quit Ararat."
/usr/bin/open -n -W -a "$app" --env "TMPDIR=$TMPDIR" --env "CFFIXED_USER_HOME=$scratch/home" \
  --args --use-mock-keychain --disable-background-networking \
  "--user-data-dir=$scratch/profile" "--ararat-db=$scratch/db.sqlite" "http://$gateway:65534/"
