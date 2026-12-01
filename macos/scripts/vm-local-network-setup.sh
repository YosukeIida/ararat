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

cdhash=$(/usr/bin/codesign -dvvv "$app" 2>&1 | /usr/bin/sed -n 's/^CDHash=\([0-9a-f]\{40\}\)$/\1/p')
[[ -n "$cdhash" ]] || { echo 'Could not read the staged Ararat CDHash.' >&2; exit 1; }
state="$HOME/Library/Application Support/Ararat VM Checks/Local Network"
echo "In the guest, choose Don't Allow. Verify Ararat is off in Local Network settings, then quit Ararat."
/usr/bin/open -n -W -a "$app" --env "TMPDIR=$TMPDIR" --env "CFFIXED_USER_HOME=$scratch/home" \
  --args --use-mock-keychain --disable-background-networking \
  "--user-data-dir=$scratch/profile" "--ararat-db=$scratch/db.sqlite" "http://$gateway:65534/"
printf 'Type denied after verifying the decision for this build: '
if ! IFS= read -r decision || [[ "$decision" != denied ]]; then
  echo 'Local Network setup was not recorded.' >&2
  exit 1
fi
/bin/mkdir -p "$state"
/usr/bin/touch "$state/$cdhash"
printf 'Recorded Local Network setup for CDHash %s\n' "$cdhash"
