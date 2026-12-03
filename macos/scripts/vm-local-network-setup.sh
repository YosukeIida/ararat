#!/bin/bash
set -euo pipefail

executable_uuid() {
  # The arm64 test guest runs without Xcode or the command-line tools.
  /usr/bin/ruby -e '
    File.open(ARGV.fetch(0), "rb") do |file|
      header = file.read(32).to_s.unpack("V8")
      abort "Expected a thin arm64 Mach-O executable" unless
        header.size == 8 && header[0, 2] == [0xfeedfacf, 0x0100000c]
      offset = 32
      header[4].times do
        file.seek(offset)
        command, size = file.read(8).to_s.unpack("V2")
        abort "Invalid Mach-O load command" unless size && size >= 8 &&
          offset + size <= 32 + header[5] && offset + size <= file.size
        if command == 0x1b
          abort "Invalid LC_UUID" unless size == 24
          hex = file.read(16).unpack1("H*").upcase
          puts [hex[0, 8], hex[8, 4], hex[12, 4], hex[16, 4], hex[20, 12]].join("-")
          exit
        end
        offset += size
      end
      abort "Missing LC_UUID"
    end
  ' "$1"
}

record_status() {
  local directory="$1" uuid="$2" record="$1/$2" expected_uid="${3:-$(id -u)}" mode source
  [[ ! -L "$directory" ]] || return 2
  [[ -e "$directory" ]] || return 1
  [[ -d "$directory" && -O "$directory" && -x "$directory" ]] || return 2
  mode=$(/usr/bin/stat -f %Lp "$directory") || return 2
  (( (8#$mode & 0022) == 0 )) || return 2
  if [[ ! -e "$record" && ! -L "$record" ]]; then
    return 1
  fi
  [[ -f "$record" && ! -L "$record" && -r "$record" ]] || return 2
  [[ $(/usr/bin/stat -f %u "$record") == "$expected_uid" ]] || return 2
  source=$(LC_ALL=C /usr/bin/awk -v uuid="$uuid" '
    NR == 1 && $0 == uuid { key = 1 }
    NR == 2 && ($0 == "helper chose Don’t Allow." ||
      ($4 ~ /^nehelper\[/ && $5 ~ /^\[com\.apple\.networkextension:/ &&
       /Local network denied by preference for .* \(net\.iodine2\.ararat\)$/)) { evidence = 1 }
    NR == 3 && /^Source: \// {
      source = substr($0, 9)
      sub(/ \([^()]*\)$/, "", source)
    }
    END {
      if (!(key && evidence && (NR == 2 || (NR == 3 && source != "")))) exit 1
      if (NR == 3) print source
    }
  ' "$record") || return 2
  [[ -z "$source" || ( -f "$source" && -r "$source" ) ]] || return 2
}

save_evidence() (
  local directory="$1" uuid="$2" evidence="$3" temporary
  umask 077
  mkdir -p "$directory" || exit 1
  temporary=$(mktemp "$directory/.record.XXXXXX") || exit 1
  trap 'rm -f -- "$temporary"' EXIT
  printf '%s\n%s\n' "$uuid" "$evidence" > "$temporary" &&
    /bin/mv -f -- "$temporary" "$directory/$uuid"
)

check_evidence() {
  case "$1" in
    denied)
      echo 'helper chose Don’t Allow.'
      ;;
    no-alert)
      LC_ALL=C /usr/bin/awk -v ready="$2" -v uuid="$3" -v executable="$4" '
        BEGIN { path = "Path " executable " for PID " }
        $4 ~ /^logger\[/ && $NF == ready { live = 1 }
        live && $4 ~ /^nehelper\[/ && $5 ~ /^\[com\.apple\.networkextension:/ {
          if (/Local network denied by preference for .* \(net\.iodine2\.ararat\)$/ &&
              pending[$4] == uuid) {
            print $0
            found = 1
            exit
          }
          if (pending[$4] && $6 == "Path" && (start = index($0, path)) &&
              substr($0, start + length(path)) ~ /^[0-9]+ does not match generic UUIDs, allowing creation of a new rule$/)
            next
          delete pending[$4]
          if ($6 == "Received" && $7 == "UUID" && $9 == "for" && $10 == "net.iodine2.ararat")
            pending[$4] = toupper($8)
        }
        END { exit !found }
      '
      ;;
    *) return 1 ;;
  esac
}

if [[ $# == 1 && $1 == --self-test ]]; then
  ready='ararat-vm-local-network-ready.test'
  uuid=12345678-1234-1234-1234-123456789ABC
  other=12345678-1234-1234-1234-123456789ABD
  executable='/Users/lume/ararat-app/Ararat.app/Contents/MacOS/Ararat'
  marker="2026-12-02 20:29:50.000 Df logger[223:1234] $ready"
  event='2026-12-02 20:29:51.275 I nehelper[224:2000] [com.apple.networkextension:] Local network denied by preference for Ararat (net.iodine2.ararat)'
  cache_hit='2026-12-02 20:29:51.270 I nehelper[224:2000] [com.apple.networkextension:] UUID cache hit for net.iodine2.ararat'
  received="2026-12-02 20:29:51.270 I nehelper[224:2000] [com.apple.networkextension:] Received UUID $uuid for net.iodine2.ararat does not match cached UUIDs ("
  evidence_log="$marker"$'\n'"$cache_hit"$'\n'"$received"$'\n    "cache entry"\n)'$'\n'"$event"
  develop_uuid=FED56C89-BE0F-3090-9FD4-770AE212A8D4
  develop_log="$marker"$'\n''2026-12-02 22:55:41.863 I  nehelper[229:4d1d] [com.apple.networkextension:] Received UUID FED56C89-BE0F-3090-9FD4-770AE212A8D4 for net.iodine2.ararat does not match cached UUIDs (
    "76676EA3-069E-3A4B-B351-4BB1998B9193"
)
2026-12-02 22:55:41.865 I  nehelper[229:4d1d] [com.apple.networkextension:] Path /Users/lume/ararat-app/Ararat.app/Contents/MacOS/Ararat for PID 1722 does not match generic UUIDs, allowing creation of a new rule
2026-12-02 22:55:41.865 I  nehelper[229:4d1d] [com.apple.networkextension:] Local network denied by preference for Ararat (net.iodine2.ararat)'
  check_evidence denied "$ready" "$uuid" "$executable" </dev/null >/dev/null
  evidence=$(check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$evidence_log")
  check_evidence no-alert "$ready" "$develop_uuid" "$executable" <<< "$develop_log" >/dev/null
  if check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$marker"$'\n'"$event" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$received"$'\n'"$marker"$'\n'"$event" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" <<< "${evidence_log/.ararat)/.ararat.preview)}" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$marker"$'\n'"${received/224:2000/224:2001}"$'\n'"$event" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$marker"$'\n'"${received/com.apple.networkextension/com.apple.other}"$'\n'"$event" ||
     check_evidence no-alert "$ready" "$other" "$executable" <<< "$evidence_log" ||
     check_evidence no-alert "$ready" "$other" "$executable" <<< "$develop_log" ||
     check_evidence no-alert "$ready" "$develop_uuid" "$executable.other" <<< "$develop_log" ||
     check_evidence '' "$ready" "$uuid" "$executable" <<< "$evidence_log"; then
    echo 'Local Network gate self-test accepted invalid evidence.' >&2
    exit 1
  fi
  scratch=$(mktemp -d)
  trap 'rm -rf -- "$scratch"' EXIT
  /usr/bin/ruby -e 'print [0xfeedfacf, 0x0100000c, 0, 2, 1, 24, 0, 0, 0x1b, 24].pack("V*"),
    [ARGV.fetch(0).delete("-")].pack("H*")' "$uuid" > "$scratch/Ararat"
  [[ $(executable_uuid "$scratch/Ararat") == "$uuid" ]]
  expect_record_status() {
    local expected="$1" actual=0
    shift
    record_status "$@" || actual=$?
    if [[ "$actual" != "$expected" ]]; then
      echo "Local Network gate self-test expected record status $expected, got $actual for $*." >&2
      exit 1
    fi
  }
  records="$scratch/records"
  expect_record_status 1 "$records" "$uuid"
  save_evidence "$records" "$uuid" "$evidence"
  expect_record_status 0 "$records" "$uuid"
  expect_record_status 1 "$records" "$other"
  expect_record_status 2 "$records" "$uuid" "$(( $(id -u) + 1 ))"
  chmod 770 "$records"
  expect_record_status 2 "$records" "$uuid"
  chmod 707 "$records"
  expect_record_status 2 "$records" "$uuid"
  chmod 700 "$records"
  ln -s "$records" "$scratch/record-link"
  expect_record_status 2 "$scratch/record-link" "$uuid"
  expect_record_status 2 "$scratch/Ararat" "$uuid"
  chmod 000 "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  chmod 600 "$records/$uuid"
  printf '%s\n' "$other" "$evidence" > "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  printf '%s\n' "$uuid" > "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  printf '%s\n' "$uuid" 'garbage evidence' > "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  archive="$scratch/archived evidence.log"
  printf '%s\n' "$uuid" "$evidence" "Source: $archive (guest log)" > "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  printf '%s\n' "$evidence_log" > "$archive"
  expect_record_status 0 "$records" "$uuid"
  printf '%s\n' 'extra line' >> "$records/$uuid"
  expect_record_status 2 "$records" "$uuid"
  echo 'Local Network gate self-test passed.'
  exit 0
fi

console_user=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser' | /usr/bin/awk '$1 == "Name" && $2 == ":" { print $3 }')
if [[ $# != 1 || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ||
      "$console_user" != $(id -un) ]]; then
  echo 'Run in the test guest console: bash vm-local-network-setup.sh /path/to/Ararat.app' >&2
  exit 2
fi
app=$(cd -- "$1" && pwd -P)
/usr/bin/codesign --verify "$app"
identity=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Contents/Info.plist")
if [[ "$identity" != net.iodine2.ararat ]]; then
  echo "Expected the dev test bundle net.iodine2.ararat, got $identity." >&2
  exit 2
fi
executable=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
uuid=$(executable_uuid "$app/Contents/MacOS/$executable")
records="$HOME/Library/Preferences/net.iodine2.ararat.vm-local-network-gate"
if record_status "$records" "$uuid"; then
  echo "Local Network gate passed: recorded denial for $uuid."
  exit 0
elif [[ $? != 1 ]]; then
  echo "Local Network gate failed: invalid record or record directory for $uuid at $records." >&2
  exit 1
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
  "(process == \"nehelper\" AND subsystem == \"com.apple.networkextension\") OR (process == \"logger\" AND eventMessage == \"$ready\")" \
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
if ! evidence=$(check_evidence "$result" "$ready" "$uuid" "$app/Contents/MacOS/$executable" < "$scratch/log"); then
  /bin/cat "$scratch/error" >&2
  /bin/cat "$scratch/log-error" >&2
  echo "Local Network gate failed: the helper did not confirm denial and no saved Ararat denial for $uuid was verified during this run." >&2
  exit 1
fi
if ! save_evidence "$records" "$uuid" "$evidence"; then
  echo "Local Network gate failed: could not record denial for $uuid at $records." >&2
  exit 1
fi
echo "Local Network gate passed: recorded $uuid after $evidence"
