#!/bin/bash
set -euo pipefail

check_evidence() {
  case "$1" in
    denied)
      echo 'Local Network gate passed: helper chose Don’t Allow.'
      ;;
    no-alert)
      LC_ALL=C /usr/bin/awk -v start="$2" '
        substr($0, 1, 19) > start && $4 ~ /^nehelper\[/ &&
        /Local network denied by preference for .* \(net\.iodine2\.ararat\)$/ && !found {
          print "Local Network gate passed: " $0
          found = 1
        }
        END { exit !found }
      '
      ;;
    *) return 1 ;;
  esac
}

if [[ $# == 1 && $1 == --self-test ]]; then
  start='2026-12-02 20:29:50'
  message='I nehelper[224:2000] [com.apple.networkextension:] Local network denied by preference for Ararat (net.iodine2.ararat)'
  check_evidence denied "$start" </dev/null
  check_evidence no-alert "$start" <<< "2026-12-02 20:29:51.275 $message"
  if check_evidence no-alert "$start" </dev/null ||
     check_evidence no-alert "$start" <<< "2026-12-02 20:29:49.999 $message" ||
     check_evidence no-alert "$start" <<< "$start.999 $message" ||
     check_evidence no-alert "$start" <<< "2026-12-02 20:29:51.275 ${message/.ararat)/.ararat.preview)}" ||
     check_evidence '' "$start" <<< "2026-12-02 20:29:51.275 $message"; then
    echo 'Local Network gate self-test accepted invalid evidence.' >&2
    exit 1
  fi
  echo 'Local Network gate self-test passed.'
  exit 0
fi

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
[[ -n "$gateway" ]] || { echo 'Local Network gate failed: no guest gateway found.' >&2; exit 1; }
scratch=$(mktemp -d "${TMPDIR%/}/ararat-local-network.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/home"

: > "$scratch/result"
: > "$scratch/error"
: > "$scratch/log"
start=$(/bin/date -u '+%Y-%m-%d %H:%M:%S')
# log show accepts whole seconds, so launch after the boundary second has elapsed.
/bin/sleep 1
/usr/bin/open -n -W -a "$helper" --stdout "$scratch/result" --stderr "$scratch/error" \
  --args "$app" "$scratch" "http://$gateway:65534/"
result=$(<"$scratch/result")
if [[ "$result" == no-alert ]]; then
  if ! /usr/bin/log show --start "$start+0000" --timezone UTC --style compact --color none --info \
    --predicate 'process == "nehelper" AND subsystem == "com.apple.networkextension" AND eventMessage CONTAINS "Local network denied by preference"' \
    > "$scratch/log"; then
    echo 'Local Network gate failed: could not read the guest’s unified log.' >&2
    exit 1
  fi
fi
if ! check_evidence "$result" "$start" < "$scratch/log"; then
  /bin/cat "$scratch/error" >&2
  echo 'Local Network gate failed: the helper did not confirm denial and no saved Ararat denial was verified during this run.' >&2
  exit 1
fi
