#!/bin/bash
set -euo pipefail

check_evidence() {
  case "$1" in
    denied)
      echo 'Local Network gate passed: helper chose Don’t Allow.'
      ;;
    no-alert)
      LC_ALL=C /usr/bin/awk -v ready="$2" '
        $4 ~ /^logger\[/ && $NF == ready { live = 1 }
        live && $4 ~ /^nehelper\[/ && $5 ~ /^\[com\.apple\.networkextension:/ &&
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
  ready='ararat-vm-local-network-ready.test'
  marker="2026-12-02 20:29:50.000 Df logger[223:1234] $ready"
  event='2026-12-02 20:29:51.275 I nehelper[224:2000] [com.apple.networkextension:] Local network denied by preference for Ararat (net.iodine2.ararat)'
  check_evidence denied "$ready" </dev/null
  check_evidence no-alert "$ready" <<< "$marker"$'\n'"$event"
  if check_evidence no-alert "$ready" <<< "$marker" ||
     check_evidence no-alert "$ready" <<< "$event"$'\n'"$marker" ||
     check_evidence no-alert "$ready" <<< "$marker"$'\n'"${event/.ararat)/.ararat.preview)}" ||
     check_evidence no-alert "$ready" <<< "$marker"$'\n'"${event/nehelper/other}" ||
     check_evidence no-alert "$ready" <<< "$marker"$'\n'"${event/com.apple.networkextension/com.apple.other}" ||
     check_evidence '' "$ready" <<< "$marker"$'\n'"$event"; then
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
/usr/bin/codesign --verify --strict \
  -R='identifier "net.iodine2.ararat.vm-local-network-setup" and certificate leaf = H"630bc0802b06bae0a78f7394dc3c288aff552706"' \
  "$helper"
gateway=$(/sbin/route -n get default | awk '/gateway:/{print $2}')
[[ -n "$gateway" ]] || { echo 'Local Network gate failed: no guest gateway found.' >&2; exit 1; }
scratch=$(mktemp -d "${TMPDIR%/}/ararat-local-network.XXXXXX")
stream_pid=
stop_stream() {
  if [[ -n "$stream_pid" ]]; then
    kill "$stream_pid" 2>/dev/null || true
    wait "$stream_pid" 2>/dev/null || true
    stream_pid=
  fi
}
trap 'stop_stream; rm -rf -- "$scratch"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir "$scratch/home"

: > "$scratch/result"
: > "$scratch/error"
ready="ararat-vm-local-network-ready.${scratch##*.}.$$"
/usr/bin/log stream --info --style compact --color none --predicate \
  "(process == \"nehelper\" AND subsystem == \"com.apple.networkextension\" AND eventMessage CONTAINS \"Local network denied by preference\") OR (process == \"logger\" AND eventMessage == \"$ready\")" \
  > "$scratch/log" 2> "$scratch/log-error" &
stream_pid=$!

# The filter banner can appear before the stream delivers its first event.
stream_ready=false
for ((attempt = 0; attempt < 50; attempt++)); do
  kill -0 "$stream_pid" 2>/dev/null || break
  /usr/bin/logger "$ready" || break
  /bin/sleep 0.1
  if LC_ALL=C /usr/bin/awk -v ready="$ready" '
    $4 ~ /^logger\[/ && $NF == ready { found = 1 }
    END { exit !found }
  ' "$scratch/log" && kill -0 "$stream_pid" 2>/dev/null; then
    stream_ready=true
    break
  fi
done
if [[ "$stream_ready" != true ]]; then
  /bin/cat "$scratch/log-error" >&2
  echo 'Local Network gate failed: the guest’s live log stream did not start.' >&2
  exit 1
fi

/usr/bin/open -n -W -a "$helper" --stdout "$scratch/result" --stderr "$scratch/error" \
  --args "$app" "$scratch" "http://$gateway:65534/"
stop_stream
result=$(<"$scratch/result")
if ! check_evidence "$result" "$ready" < "$scratch/log"; then
  /bin/cat "$scratch/error" >&2
  /bin/cat "$scratch/log-error" >&2
  echo 'Local Network gate failed: the helper did not confirm denial and no saved Ararat denial was verified during this run.' >&2
  exit 1
fi
