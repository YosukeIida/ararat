#!/bin/bash
set -euo pipefail

vm=${ARARAT_TEST_VM:-}
mode=${1:-valid}
[[ $# -le 1 && ( $mode == valid || $mode == invalid || $mode == stay || $mode == leave ) &&
   $vm =~ ^ararat-[a-z0-9]+(-[a-z0-9]+)*$ && $vm != ararat-base && $vm != ararat-secretary && $vm != ararat-test &&
   $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) == 1 && $(id -un) == lume &&
   $(stat -f %Su /dev/console) == lume ]] || {
  echo "Run ARARAT_TEST_VM=ararat-<unit> $0 [valid|invalid|stay|leave] in the disposable guest console" >&2
  exit 2
}
scripts="$(cd -- "$(dirname -- "$0")" && pwd)"
umask 077
mkdir -p "$HOME/Applications"
scratch="$(mktemp -d "$HOME/Applications/ararat-update.XXXXXX")"
printf 'Test files and logs are in %s\n' "$scratch"
app="$scratch/Ararat Preview.app"
plist="$app/Contents/Info.plist"
ditto -x -k "$scripts/installed.zip" "$scratch"
codesign --verify --deep --strict "$app"
[[ $(plutil -extract CFBundleVersion raw -o - "$plist") == 1000 &&
   $(plutil -extract SUFeedURL raw -o - "$plist") == http://localhost:8765/appcast.xml ]]
LC_ALL=C grep -aqF ARARAT_SPARKLE_VM_ONLY "$app/Contents/MacOS/Ararat"

log="$scratch/http.log"
/usr/bin/ruby "$scripts/vm-update-server.rb" "$scripts/feed" "$mode" > "$log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true' EXIT
if [[ $mode == stay || $mode == leave ]]; then
  touch "$scratch/stay"
  if [[ $mode == leave ]]; then touch "$scratch/leave"; fi
  capture_lifecycle() {
    [[ -n ${old:-} ]] || return 1
    /usr/bin/log show --last 15m --style compact --predicate \
      "processIdentifier == $old AND subsystem == \"net.iodine2.ararat\" AND category == \"lifecycle\"" > "$scratch/lifecycle.log"
  }
  trap '[[ -s "$scratch/lifecycle.log" ]] || capture_lifecycle || true; echo "Could not reproduce Stay sequence. Inspect $scratch" >&2; cat "$scratch/events" >&2 2>/dev/null || true' ERR
fi
observe_alert() {
  [[ $mode == stay || $mode == leave ]] || return 0
  {
    date -u '+%Y-%m-%dT%H:%M:%SZ'
    /bin/ps -axo pid,lstart,comm | grep -E '(/| )UserNotificationCenter$' || true
    "$scripts/update-alert" || echo "observer unavailable"
  } > "$scratch/alert-$1.log" 2>&1
}
stage_healthy() {
  [[ ! -e "$scratch/failed" ]] && kill -0 "$server" 2>/dev/null
}
await_stage() {
  local deadline=$((SECONDS + $1)) stage=$2
  shift 2
  until "$@"; do
    if (( SECONDS >= deadline )) || ! stage_healthy; then
      if (( SECONDS >= deadline )) && stage_healthy && [[ $stage == observation || $stage == manual-exit ]] &&
         [[ -f "$scratch/timed-out" ]] &&
         cmp -s "$scratch/started-1000" "$scratch/timed-out"; then
        observe_alert blocked
        local result=0 message
        message=$(/usr/bin/ruby "$scripts/vm-update-stay.rb" "$scratch" blocked "$old") || result=$?
        if [[ $result == 3 ]]; then
          capture_lifecycle || true
          if stage_healthy && kill -0 "$old" 2>/dev/null; then
            printf '%s\n' "$message" > "$scratch/blocked.log"
            cat "$scratch/blocked.log" "$scratch/alert-blocked.log" >&2
            exit 3
          fi
        fi
      fi
      echo "Failed waiting for $stage in $scratch" >&2
      tail -n 30 "$log" "$scratch/browser.log" >&2 || true
      return 1
    fi
    sleep 1
  done
  echo "Observed $stage"
}
gone() { ! kill -0 "$1" 2>/dev/null; }
await_stage 10 listener grep -qx listening "$log"
observe_alert before
"$app/Contents/MacOS/Ararat" --use-mock-keychain --user-data-dir="$scratch/profile" \
  --ararat-db="$scratch/workspace.sqlite" > "$scratch/browser.log" 2>&1 &
old=$!
await_stage 60 startup test -f "$scratch/started-1000"
[[ $(<"$scratch/started-1000") == "1000 $old $app" ]]
observe_alert launch
await_stage 60 appcast grep -qx 'sent /appcast.xml' "$log"
if [[ $mode == invalid ]]; then
  await_stage 60 rejection test -f "$scratch/invalid-signature"
  cmp "$scratch/started-1000" "$scratch/invalid-signature"
else
  await_stage 120 download grep -qx 'sent /Ararat-Preview-1001.zip' "$log"
  await_stage 120 relaunch test -f "$scratch/relaunch"
  cmp "$scratch/started-1000" "$scratch/relaunch"
fi
if [[ $mode == stay ]]; then
  await_stage 160 observation test -f "$scratch/observed"
  cmp "$scratch/started-1000" "$scratch/observed"
  grep -qx "sent /stay" "$log"
  [[ ! -e "$scratch/failed" && ! -e "$scratch/invalid-signature" && ! -e "$scratch/exited-1000" &&
     ! -e "$scratch/started-1001" && $(plutil -extract CFBundleVersion raw -o - "$plist") == 1000 ]]
  kill -0 "$old"
  capture_lifecycle
  /usr/bin/ruby "$scripts/vm-update-stay.rb" "$scratch" "$mode" "$old"
  echo "Preview 1000 ($old) survived at $app"
  exit 0
fi
if [[ $mode == leave ]]; then
  await_stage 160 manual-exit gone "$old"
  wait "$old"
  cmp "$scratch/started-1000" "$scratch/exited-1000"
  grep -qx "sent /stay" "$log"
  [[ ! -e "$scratch/failed" && ! -e "$scratch/invalid-signature" ]]
  sleep 60
  capture_lifecycle
  /usr/bin/ruby "$scripts/vm-update-stay.rb" "$scratch" "$mode" "$old" > "$scratch/observation.log"
  {
    if version=$(plutil -extract CFBundleVersion raw -o - "$plist") && [[ $version =~ ^[0-9]+$ ]]; then
      echo "Installed CFBundleVersion=$version at $app"
      if [[ $version == 1001 ]]; then echo "1001 installed=yes"; else echo "1001 installed=no"; fi
    else
      echo "1001 installed=unknown (missing bundle version)"
    fi
  } >> "$scratch/observation.log"
  cat "$scratch/observation.log"
  exit 0
fi
await_stage 60 quit gone "$old"
wait "$old"
cmp "$scratch/started-1000" "$scratch/exited-1000"
if [[ $mode == invalid ]]; then
  [[ ! -e "$scratch/relaunch" && ! -e "$scratch/started-1001" &&
     $(plutil -extract CFBundleVersion raw -o - "$plist") == 1000 ]]
  if grep -q 'GET /Ararat-Preview-1001.zip' "$log"; then exit 1; fi
  echo "Sparkle rejected the invalid feed signature before downloading the ZIP."
  exit 0
fi
await_stage 120 restart test -f "$scratch/started-1001"
read -r build new path < "$scratch/started-1001"
[[ $build == 1001 && $new =~ ^[1-9][0-9]*$ && $new != "$old" && $path == "$app" ]]
await_stage 60 shutdown gone "$new"
cmp "$scratch/started-1001" "$scratch/exited-1001"
[[ $(plutil -extract CFBundleVersion raw -o - "$plist") == 1001 ]]
codesign --verify --deep --strict "$app"
printf 'Sparkle relaunched 1000 (%s) as 1001 (%s) at %s\n' "$old" "$new" "$app"
