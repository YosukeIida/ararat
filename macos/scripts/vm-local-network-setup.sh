#!/bin/bash
set -euo pipefail

lan_evidence='probe received a TCP response from the guest gateway without a Local Network alert.'
alert_timeout=10
launch_seconds=20
search_seconds=25
dismiss_seconds=5
quit_seconds=5
kill_seconds=5
probe_timeout=$((launch_seconds + search_seconds + dismiss_seconds + quit_seconds + kill_seconds))

require_test_console() {
  if [[ $1 != lume ]]; then
    echo "Guest preflight failed: expected lume on the console, found ${1:-no console user}." >&2
    return 2
  fi
}

prepare_console() {
  local lock
  echo 'Before console setup:'
  /usr/bin/defaults -currentHost read com.apple.screensaver idleTime 2>/dev/null || echo 'Screen saver idle time is unset.'
  /usr/sbin/sysadminctl -screenLock status
  /usr/bin/defaults -currentHost write com.apple.screensaver idleTime -int 0
  echo 'After console setup:'
  /usr/bin/defaults -currentHost read com.apple.screensaver idleTime
  lock=$(/usr/sbin/sysadminctl -screenLock status 2>&1)
  printf '%s\n' "$lock"
  if [[ $(/usr/bin/defaults -currentHost read com.apple.screensaver idleTime) != 0 ||
        $lock != *'screenLock is off' ]]; then
    echo 'Guest console setup failed: the screen saver or screen lock is still enabled.' >&2
    return 1
  fi
}

helper_cli_version() {
  local version
  # shortcut: version 1 identifies the installed base helper, rebuild any phase-budget bundle stamped 1.
  version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$1/Contents/Info.plist") || return 1
  case "$version" in
    1|2) printf '%s\n' "$version" ;;
    *) printf 'Unsupported Local Network helper bundle version: %s\n' "$version" >&2; return 1 ;;
  esac
}

run_helper() {
  local mode="$1" scratch="$2" timeout=$alert_timeout status=0
  shift 2
  if [[ "$mode" == --probe ]]; then
    timeout=$probe_timeout
    if [[ "$helper_cli" == 2 ]]; then
      set -- "$mode" "$scratch" "$@" "$search_seconds" "$dismiss_seconds" "$quit_seconds" "$kill_seconds"
    else
      set -- "$1" "$scratch" "$2"
    fi
  elif [[ "$helper_cli" == 2 ]]; then
    set -- "$mode" "$scratch"
  else
    set -- "$mode"
  fi
  trace "$scratch" "mode=$mode budget_seconds=$timeout gate_pid=$$ helper_cli=$helper_cli"
  ARARAT_CONSOLE_TRACE_DIR="$scratch" /bin/bash "$console_runner" "$timeout" /usr/bin/open -n -W -a "$helper" \
    --stdout "$scratch/result" --stderr "$scratch/error" --args "$@" || status=$?
  trace "$scratch" "console-return status=$status"
  if [[ -f "$scratch/console-timeout" ]]; then
    /bin/cat "$scratch/timeline" "$scratch/error" >&2
    printf 'Local Network helper %s timed out after %s s. Diagnostics retained at %s\n' "$mode" "$timeout" "$scratch" >&2
  fi
  return "$status"
}

trace() {
  printf '%s %s\n' "$(/usr/bin/perl -MTime::HiRes=time -e 'printf "%.6f", time')" "$2" >> "$1/timeline" || true
}

finish_attempt() {
  local directory="$1" status="$2" export_root="${ARARAT_LOCAL_NETWORK_DIAGNOSTICS_DIR:-}" export_path entry
  trace "$directory" "gate-exit status=$status"
  if (( status == 0 )); then
    rm -rf -- "$directory"
    return
  fi
  printf 'Local Network gate diagnostics retained at %s\n' "$directory" >&2
  [[ -n "$export_root" ]] || return 0
  export_path="$export_root/${directory##*/}"
  if ! mkdir -p -- "$export_root" || ! mkdir -m 700 -- "$export_path"; then
    printf 'Could not export Local Network diagnostics to %s\n' "$export_path" >&2
    return 0
  fi
  for entry in timeline metadata result error launch-error log log-error packets capture-error \
      console-timeout probe-decided pre-alert-check alert-check; do
    if [[ -e "$directory/$entry" ]] && ! /bin/cp -R -- "$directory/$entry" "$export_path/"; then
      printf 'Could not export Local Network diagnostic %s to %s\n' "$entry" "$export_path" >&2
    fi
  done
}

check_guest_alerts() (
  local scratch="$1" launch_status=0
  local race='^Unable to block on (application \(GetProcessPID\(\) returned [0-9]+\)|applications \(initial call to kevent\(\) failed: No such process\))$'
  mkdir -m 700 "$scratch"
  : > "$scratch/result"
  : > "$scratch/error"
  run_helper --check-alerts "$scratch" 2>"$scratch/launch-error" || launch_status=$?
  if [[ $(<"$scratch/result") != 'No on-screen system alert' || -f "$scratch/console-timeout" ]] ||
     /usr/bin/grep -Eq ' helper-exit status=[1-9]' "$scratch/timeline" ||
     { (( launch_status != 0 )) && ! /usr/bin/grep -Eq "$race" "$scratch/launch-error"; }; then
    /bin/cat "$scratch/launch-error" "$scratch/error" >&2
    echo 'Guest alert check did not confirm a clear screen.' >&2
    exit 1
  fi
  /usr/bin/sed -E "/$race/d" "$scratch/launch-error" >&2
)

record_uuid_cache() {
  local uuid="$1" cache="$2" plist state=unreadable
  if [[ ! -e "$cache" ]]; then
    state=missing
  elif plist=$(/usr/bin/plutil -convert xml1 -o - "$cache" 2>/dev/null) ||
       plist=$(/usr/bin/sudo -S -p '' -- /usr/bin/plutil -convert xml1 -o - "$cache" <<< "$console_user" 2>/dev/null); then
    state=no-text-match
    if /usr/bin/grep -Fiq -e "<string>$uuid</string>" -e "<key>$uuid</key>" <<< "$plist"; then
      state=match
    fi
  fi
  printf 'uuid_cache=%s\nuuid_cache_path=%s\n' "$state" "$cache"
}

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
  source=$(LC_ALL=C /usr/bin/awk -v uuid="$uuid" -v lan_evidence="$lan_evidence" '
    NR == 1 && $0 == uuid { key = 1 }
    NR == 2 && ($0 == "helper chose Don’t Allow." || $0 == lan_evidence ||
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

probe_port() {
  local port="${ARARAT_LOCAL_NETWORK_PROBE_PORT:-}"
  if [[ -z "$port" ]]; then
    /usr/bin/jot -r 1 49152 65535
  elif [[ "$port" =~ ^[1-9][0-9]{0,4}$ ]] && (( port <= 65535 )); then
    printf '%s\n' "$port"
  else
    echo 'Local Network gate failed: invalid ARARAT_LOCAL_NETWORK_PROBE_PORT.' >&2
    return 1
  fi
}

capture_is_ready() {
  /usr/bin/grep -qs '^listening on ' "$1/capture-error" "$1/packets"
}

wait_for_capture() {
  local attempt
  for ((attempt = 0; attempt < 20; attempt++)); do
    if capture_is_ready "$1"; then
      return 0
    fi
    /bin/sleep 0.1
  done
  return 1
}

probe_received_response() {
  LC_ALL=C /usr/bin/awk -v target="$1.$2:" '
    $1 ~ /^[0-9]+\.[0-9]+$/ && $2 == "IP" { sub(/^[^[:space:]]+[[:space:]]+/, "") }
    $1 != "IP" || $3 != ">" || $5 != "Flags" { next }
    $4 == target && $6 == "[S]," && $7 == "seq" && $8 ~ /^[0-9]+,$/ {
      expected[$2] = ($8 + 1) % 4294967296
    }
    $2 ":" == target && ($6 == "[S.]," || $6 == "[R.],") {
      peer = substr($4, 1, length($4) - 1)
      for (i = 7; i < NF; i++)
        if ($i == "ack" && $(i+1) ~ /^[0-9]+,$/ &&
            peer in expected && $(i+1) + 0 == expected[peer]) matched = 1
    }
    END { exit !matched }
  '
}

check_evidence() {
  case "$1" in
    denied)
      echo 'helper chose Don’t Allow.'
      ;;
    no-alert)
      LC_ALL=C /usr/bin/awk -v ready="$2" -v uuid="$3" -v executable="$4" \
        -v finished="${5:-}" -v probe_response="${6:-false}" -v early="${7:-false}" -v lan_evidence="$lan_evidence" '
        BEGIN { path = "Path " executable " for PID " }
        $4 ~ /^logger\[/ && $NF == ready { live = 1 }
        live && $4 ~ /^logger\[/ && $NF == finished { complete = 1 }
        live && !complete && $4 ~ /^nehelper\[/ && $5 ~ /^\[com\.apple\.networkextension:/ {
          if (/Showing local network alert for net\.iodine2\.ararat( |$)/)
            alert = 1
          if (/Local network denied by preference for .* \(net\.iodine2\.ararat\)$/ &&
              pending[$4] == uuid) denial = $0
          if (pending[$4] && $6 == "Path" && (start = index($0, path)) &&
              substr($0, start + length(path)) ~ /^[0-9]+ does not match generic UUIDs, allowing creation of a new rule$/)
            next
          delete pending[$4]
          if ($6 == "Received" && $7 == "UUID" && $9 == "for" && $10 == "net.iodine2.ararat")
            pending[$4] = toupper($8)
        }
        END {
          if (alert) exit 1
          if (denial != "") print denial
          else if (live && (complete || early == "true") && probe_response == "true") print lan_evidence
          else exit 1
        }
      '
      ;;
    *) return 1 ;;
  esac
}

signal_probe_decision() {
  local directory="$1" capture_ready="$2" gateway="$3" port="$4" ready="$5" uuid="$6" executable="$7"
  local probe_response=false
  if [[ "$capture_ready" == true ]] && probe_received_response "$gateway" "$port" < "$directory/packets"; then
    probe_response=true
  fi
  if check_evidence no-alert "$ready" "$uuid" "$executable" '' "$probe_response" true < "$directory/log" >/dev/null; then
    trace "$directory" "probe-decided probe_response=$probe_response"
    : > "$directory/probe-decided"
    return 0
  fi
  return 1
}

if [[ $# == 1 && $1 == --self-test ]]; then
  /bin/bash "$(dirname -- "$0")/vm-run-in-console.sh" --self-test
  [[ $(ARARAT_LOCAL_NETWORK_PROBE_PORT=65535 probe_port) == 65535 ]]
  for invalid_port in 0 65536 08 '1+1'; do
    if ARARAT_LOCAL_NETWORK_PROBE_PORT="$invalid_port" probe_port 2>/dev/null; then
      echo 'Local Network gate self-test accepted an invalid probe port.' >&2
      exit 1
    fi
  done
  require_test_console lume
  for other_console in root loginwindow ''; do
    if require_test_console "$other_console" 2>/dev/null; then
      echo 'Guest preflight self-test accepted a different console user.' >&2
      exit 1
    fi
  done
  ready='ararat-vm-local-network-ready.test'
  uuid=12345678-1234-1234-1234-123456789ABC
  other=12345678-1234-1234-1234-123456789ABD
  executable='/Users/lume/ararat-app/Ararat.app/Contents/MacOS/Ararat'
  marker="2026-12-02 20:29:50.000 Df logger[223:1234] $ready"
  finished='ararat-vm-local-network-finished.test'
  end_marker="2026-12-02 20:30:21.000 Df logger[225:1234] $finished"
  alert='2026-12-02 20:29:51.275 I nehelper[224:2000] [com.apple.networkextension:] Showing local network alert for net.iodine2.ararat even though not in the foreground'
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
     check_evidence no-alert "$ready" "$uuid" "$executable" <<< "$evidence_log"$'\n'"$alert" ||
     check_evidence '' "$ready" "$uuid" "$executable" <<< "$evidence_log"; then
    echo 'Local Network gate self-test accepted invalid evidence.' >&2
    exit 1
  fi
  gateway=192.168.64.1
  port=65534
  syn='IP 192.168.64.3.49164 > 192.168.64.1.65534: Flags [S], seq 1202555647, win 65535, length 0'
  rst='IP 192.168.64.1.65534 > 192.168.64.3.49164: Flags [R.], seq 0, ack 1202555648, win 0, length 0'
  syn_ack='IP 192.168.64.1.65534 > 192.168.64.3.49164: Flags [S.], seq 123, ack 1202555648, win 65535, length 0'
  probe_received_response "$gateway" "$port" <<< "$syn"$'\n'"$rst"
  probe_received_response "$gateway" "$port" <<< "$syn"$'\n'"$syn_ack"
  probe_received_response "$gateway" "$port" <<< "1764707390.100001 $syn"$'\n'"1764707390.100002 $rst"
  no_alert="$marker"$'\n'"$end_marker"
  [[ $(check_evidence no-alert "$ready" "$uuid" "$executable" "$finished" true <<< "$no_alert") == "$lan_evidence" ]]
  if probe_received_response "$gateway" "$port" <<< "$syn" ||
     probe_received_response "$gateway" "$port" <<< "$rst" ||
     probe_received_response "$gateway" "$port" <<< "$syn"$'\n'"${rst/49164/49165}" ||
     probe_received_response "$gateway" "$port" <<< "$syn"$'\n'"${rst/1202555648/1202555649}" ||
     probe_received_response "$gateway" 65535 <<< "$syn"$'\n'"$rst" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" "$finished" false <<< "$no_alert" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" "$finished" true <<< "$marker" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" "$finished" true <<< "$end_marker" ||
     check_evidence no-alert "$ready" "$uuid" "$executable" "$finished" true <<< "$marker"$'\n'"$alert"$'\n'"$end_marker" ||
     check_evidence '' "$ready" "$uuid" "$executable" "$finished" true <<< "$no_alert"; then
    echo 'Local Network gate self-test accepted invalid TCP response or alert evidence.' >&2
    exit 1
  fi
  scratch=$(mktemp -d)
  trap 'rm -rf -- "$scratch"' EXIT
  (
    kill() { return 1; }
    : > "$scratch/packets"
    : > "$scratch/capture-error"
    if capture_is_ready "$scratch"; then
      echo 'Local Network gate self-test reported readiness without the tcpdump banner.' >&2
      exit 1
    fi
    printf 'listening on en0, link-type EN10MB\n' > "$scratch/capture-error"
    wait_for_capture "$scratch"
  )
  printf '%s\n' "$evidence_log" > "$scratch/log"
  signal_probe_decision "$scratch" false "$gateway" "$port" "$ready" "$uuid" "$executable"
  [[ -f "$scratch/probe-decided" ]]
  rm -- "$scratch/probe-decided"
  printf '%s\n' "$syn" > "$scratch/packets"
  printf '%s\n' "$marker" > "$scratch/log"
  if signal_probe_decision "$scratch" true "$gateway" "$port" "$ready" "$uuid" "$executable"; then
    echo 'Local Network gate self-test stopped searching without a TCP reply.' >&2
    exit 1
  fi
  [[ ! -e "$scratch/probe-decided" ]]
  printf '%s\n' "$syn" "$syn_ack" > "$scratch/packets"
  : > "$scratch/log"
  if signal_probe_decision "$scratch" true "$gateway" "$port" "$ready" "$uuid" "$executable"; then
    echo 'Local Network gate self-test stopped searching without a ready marker.' >&2
    exit 1
  fi
  [[ ! -e "$scratch/probe-decided" ]]
  printf '%s\n' "$marker" > "$scratch/log"
  signal_probe_decision "$scratch" true "$gateway" "$port" "$ready" "$uuid" "$executable"
  [[ -f "$scratch/probe-decided" ]]
  rm -- "$scratch/probe-decided"
  printf '%s\n' "$marker" "$alert" > "$scratch/log"
  if signal_probe_decision "$scratch" true "$gateway" "$port" "$ready" "$uuid" "$executable"; then
    echo 'Local Network gate self-test stopped searching with an alert pending.' >&2
    exit 1
  fi
  [[ ! -e "$scratch/probe-decided" ]]

  console_runner="$scratch/console-runner"
  cat > "$console_runner" <<'CONSOLE'
#!/bin/bash
set -eu
timeout=$1
helper=$6
directory=$ARARAT_CONSOLE_TRACE_DIR
[[ $8 == "$directory/result" && ${10} == "$directory/error" && ${11} == --args ]]
shift 11
/bin/bash "$helper/stub" "$timeout" "$directory" "$@" > "$directory/result"
if [[ -f "$directory/force-timeout" ]]; then
  : > "$directory/console-timeout"
  exit 1
fi
CONSOLE
  mkdir -p "$scratch/old helper/Contents" "$scratch/new helper/Contents"
  cat > "$scratch/old helper/stub" <<'OLD'
set -eu
if [[ $1 == 10 && $# == 3 && $3 == --check-alerts ]]; then
  echo 'No on-screen system alert'
  exit 0
fi
[[ $1 == 60 && $# == 5 && $3 == 'Ararat Test.app' && $4 == "$2" && $5 == http://gateway/ ]]
echo 'no-alert'
OLD
  cat > "$scratch/new helper/stub" <<'NEW'
set -eu
if [[ $1 == 10 && $# == 4 && $3 == --check-alerts && $4 == "$2" ]]; then
  echo 'No on-screen system alert'
  exit 0
fi
[[ $1 == 60 && $# == 10 && $3 == --probe && $4 == "$2" && $5 == 'Ararat Test.app' &&
   $6 == http://gateway/ && "${*:7}" == '25 5 5 5' ]]
echo 'no-alert'
NEW
  for version in 1 2; do
    if [[ $version == 1 ]]; then helper="$scratch/old helper"; else helper="$scratch/new helper"; fi
    printf '<plist version="1.0"><dict><key>CFBundleVersion</key><string>%s</string></dict></plist>\n' \
      "$version" > "$helper/Contents/Info.plist"
    helper_cli=$(helper_cli_version "$helper")
    [[ $helper_cli == "$version" ]]
    run_helper --check-alerts "$scratch"
    [[ $(<"$scratch/result") == 'No on-screen system alert' ]]
    run_helper --probe "$scratch" 'Ararat Test.app' http://gateway/
    [[ $(<"$scratch/result") == 'no-alert' ]]
    timed_out="$scratch/timed-out-$version"
    mkdir "$timed_out"
    : > "$timed_out/error"
    : > "$timed_out/force-timeout"
    launch_status=0
    run_helper --probe "$timed_out" 'Ararat Test.app' http://gateway/ 2>"$scratch/timeout-error" || launch_status=$?
    [[ $launch_status == 1 && -f "$timed_out/console-timeout" ]]
    finish_attempt "$timed_out" 1 2>>"$scratch/timeout-error"
    [[ -d "$timed_out" ]]
    /usr/bin/grep -Fq "Diagnostics retained at $timed_out" "$scratch/timeout-error"
    /usr/bin/grep -Eq "^[0-9]+\.[0-9]{6} mode=--probe budget_seconds=60 gate_pid=[0-9]+ helper_cli=$version$" "$scratch/timeout-error"
    /usr/bin/grep -Eq '^[0-9]+\.[0-9]{6} console-return status=1$' "$scratch/timeout-error"
  done
  mkdir -p "$scratch/probe/"{home,pre-alert-check,alert-check}
  : > "$scratch/probe/pre-alert-check/result"
  : > "$scratch/probe/alert-check/result"
  : > "$scratch/probe/metadata"
  ARARAT_LOCAL_NETWORK_DIAGNOSTICS_DIR="$scratch/export" finish_attempt "$scratch/probe" 1 2>"$scratch/retain-error"
  /usr/bin/grep -Fxq "Local Network gate diagnostics retained at $scratch/probe" "$scratch/retain-error"
  [[ -d "$scratch/probe/home" && ! -e "$scratch/export/probe/home" ]]
  [[ -f "$scratch/export/probe/metadata" && -f "$scratch/export/probe/timeline" ]]
  [[ -f "$scratch/export/probe/pre-alert-check/result" && -f "$scratch/export/probe/alert-check/result" ]]
  mkdir "$scratch/completed"
  ARARAT_LOCAL_NETWORK_DIAGNOSTICS_DIR="$scratch/export" finish_attempt "$scratch/completed" 0
  [[ ! -e "$scratch/completed" && ! -e "$scratch/export/completed" ]]
  [[ $(record_uuid_cache "$uuid" "$scratch/missing-cache") == uuid_cache=missing$'\n'* ]]
  printf '<plist version="1.0"><array><string>%s</string></array></plist>\n' "$uuid" > "$scratch/cache"
  [[ $(record_uuid_cache "$uuid" "$scratch/cache") == uuid_cache=match$'\n'* ]]
  [[ $(record_uuid_cache "$other" "$scratch/cache") == uuid_cache=no-text-match$'\n'* ]]
  (
    cat > "$console_runner" <<'CONSOLE'
set -eu
directory=$ARARAT_CONSOLE_TRACE_DIR
(
  printf '%s\n' "$result" > "$directory/result"
  if [[ -n "$helper_status" ]]; then
    echo "1.000000 helper-exit status=$helper_status helper_pid=42" >> "$directory/timeline"
  fi
)
printf '%s\n' "$warning" 'Other launch diagnostic.' >&2
exit "$open_status"
CONSOLE
    export result helper_status open_status warning
    for scenario in kevent pid normal alert empty helper launch; do
      result='No on-screen system alert'
      helper_status=0
      open_status=1
      warning='Unable to block on applications (initial call to kevent() failed: No such process)'
      case "$scenario" in
        pid) warning='Unable to block on application (GetProcessPID() returned 18446744073709551016)'; helper_status='' ;;
        normal) open_status=0 ;;
        alert) result='On-screen system alert' ;;
        empty) result='' ;;
        helper) helper_status=1 ;;
        launch) warning='Unable to launch application' ;;
      esac
      status=0
      check_guest_alerts "$scratch/alert-$scenario" 2>"$scratch/alert-error" || status=$?
      case "$scenario" in
        kevent|pid|normal)
          [[ $status == 0 && $(<"$scratch/alert-error") == 'Other launch diagnostic.' ]] ||
            { cat "$scratch/alert-error" >&2; exit 1; }
          ;;
        *)
          [[ $status == 1 ]] || { echo "Guest alert self-test accepted $scenario." >&2; exit 1; }
          /usr/bin/grep -Fxq "$warning" "$scratch/alert-error" || exit 1
          ;;
      esac
    done
  )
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
  save_evidence "$records" "$uuid" "$lan_evidence"
  expect_record_status 0 "$records" "$uuid"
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

temp_root=$(cd -- "${TMPDIR:-/tmp}" && pwd -P)
scratch=$(mktemp -d "$temp_root/ararat-local-network.XXXXXX")
stream_pid=
capture_pid=
observer_pid=

stop_stream() {
  if [[ -n "$stream_pid" ]]; then
    kill "$stream_pid" 2>/dev/null || true
    wait "$stream_pid" 2>/dev/null || true
    stream_pid=
  fi
}
stop_capture() {
  local status=0
  if [[ -n "$capture_pid" ]]; then
    trace "$scratch" "capture-stop pid=$capture_pid"
    kill "$capture_pid" 2>/dev/null || true
    wait "$capture_pid" 2>/dev/null || status=$?
    trace "$scratch" "capture-return status=$status"
    capture_pid=
  fi
}
stop_observer() {
  if [[ -n "$observer_pid" ]]; then
    kill "$observer_pid" 2>/dev/null || true
    wait "$observer_pid" 2>/dev/null || true
    observer_pid=
  fi
}

trap 'status=$?; stop_observer; stop_capture; stop_stream; finish_attempt "$scratch" "$status"; exit "$status"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trace "$scratch" "gate-start pid=$$"
printf 'guest_boot_time=%s\n' "$(/usr/sbin/sysctl -n kern.boottime 2>/dev/null || echo unknown)" > "$scratch/metadata"
if [[ $# != 1 || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 || $(id -un) != lume ]]; then
  echo 'Run as lume in the test VM: bash vm-local-network-setup.sh /path/to/Ararat.app|--check-alerts|--prepare-console' >&2
  exit 2
fi
console_user=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser' | /usr/bin/awk '$1 == "Name" && $2 == ":" { print $3 }')
require_test_console "$console_user"
console_runner="$(cd -- "$(dirname -- "$0")" && pwd)/vm-run-in-console.sh"
helper='/Applications/Ararat VM Local Network Setup.app'
if [[ ! -d "$helper" ]]; then
  echo "Install the signed VM Local Network helper at $helper." >&2
  exit 1
fi
/usr/bin/codesign --verify --strict \
  -R='identifier "net.iodine2.ararat.vm-local-network-setup" and certificate leaf = H"630bc0802b06bae0a78f7394dc3c288aff552706"' \
  "$helper"
helper_version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$helper/Contents/Info.plist" 2>/dev/null || echo unknown)
helper_hash=$(/usr/bin/shasum -a 256 "$helper/Contents/MacOS/AraratVMLocalNetworkSetup" 2>/dev/null) || helper_hash=unknown
printf 'helper_version=%s\nhelper_sha256=%s\n' "$helper_version" "${helper_hash%% *}" >> "$scratch/metadata"
helper_cli=$(helper_cli_version "$helper")
trace "$scratch" 'pre-alert-check'
check_guest_alerts "$scratch/pre-alert-check"
case "$1" in
  --check-alerts) echo 'No on-screen system alert'; exit 0 ;;
  --prepare-console) prepare_console; exit 0 ;;
esac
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
record=0
record_status "$records" "$uuid" || record=$?
printf 'browser_uuid=%s\ngate_record_status=%s\n' "$uuid" "$record" >> "$scratch/metadata"
if (( record == 0 )); then
  echo "Local Network gate passed: recorded evidence for $uuid."
  exit 0
elif (( record != 1 )); then
  echo "Local Network gate failed: invalid record or record directory for $uuid at $records." >&2
  exit 1
fi
trace "$scratch" 'uuid-cache-snapshot'
record_uuid_cache "$uuid" /Library/Preferences/com.apple.networkextension.uuidcache.plist >> "$scratch/metadata"
route=$(/sbin/route -n get -inet default)
gateway=$(/usr/bin/awk '$1 == "gateway:" { print $2 }' <<< "$route")
interface=$(/usr/bin/awk '$1 == "interface:" { print $2 }' <<< "$route")
printf 'interface=%s\ngateway=%s\n' "$interface" "$gateway" >> "$scratch/metadata"
[[ "$gateway" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] ||
  { echo 'Local Network gate failed: no IPv4 guest gateway found.' >&2; exit 1; }
port=$(probe_port)
printf 'port=%s\n' "$port" >> "$scratch/metadata"
mkdir "$scratch/home"

: > "$scratch/result"
: > "$scratch/error"
ready="ararat-vm-local-network-ready.${scratch##*.}.$$"
finished="ararat-vm-local-network-finished.${scratch##*.}.$$"
/usr/bin/log stream --info --style compact --color none --predicate \
  "(process == \"nehelper\" AND subsystem == \"com.apple.networkextension\") OR (process == \"logger\" AND (eventMessage == \"$ready\" OR eventMessage == \"$finished\"))" \
  > "$scratch/log" 2> "$scratch/log-error" &
stream_pid=$!

# The filter banner can appear before the stream delivers its first event.
wait_for_log_marker() {
  local marker="$1" attempt
  trace "$scratch" "log-marker-wait marker=$marker"
  for ((attempt = 0; attempt < 50; attempt++)); do
    kill -0 "$stream_pid" 2>/dev/null || break
    /usr/bin/logger "$marker" || break
    /bin/sleep 0.1
    if LC_ALL=C /usr/bin/awk -v marker="$marker" '
      $4 ~ /^logger\[/ && $NF == marker { found = 1 }
      END { exit !found }
    ' "$scratch/log" && kill -0 "$stream_pid" 2>/dev/null; then
      trace "$scratch" "log-marker-seen marker=$marker"
      return 0
    fi
  done
  trace "$scratch" "log-marker-missing marker=$marker"
  return 1
}
if ! wait_for_log_marker "$ready"; then
  /bin/cat "$scratch/log-error" >&2
  echo 'Local Network gate failed: the guest’s live log stream did not start.' >&2
  exit 1
fi

capture_ready=false
if [[ "$interface" =~ ^[a-zA-Z][a-zA-Z0-9]*$ ]]; then
  capture=(/usr/sbin/tcpdump -i "$interface" -nn -tt -l -S -p)
  # The disposable Lume guest uses its default test account for sudo, like the runner.
  capture=(/usr/bin/sudo -S -p '' -- "${capture[@]}" -Z "$console_user")
  LC_ALL=C "${capture[@]}" "ip and tcp and host $gateway and port $port and tcp[tcpflags] & (tcp-syn|tcp-rst) != 0" \
    <<< "$console_user" > "$scratch/packets" 2> "$scratch/capture-error" &
  capture_pid=$!
  trace "$scratch" "capture-start pid=$capture_pid"
  if wait_for_capture "$scratch"; then
    capture_ready=true
  fi
else
  echo 'Could not capture packets: no guest default-route interface found.' > "$scratch/capture-error"
fi
trace "$scratch" "capture-ready value=$capture_ready"

if [[ "$helper_cli" == 2 ]]; then
  (
    until signal_probe_decision "$scratch" "$capture_ready" "$gateway" "$port" "$ready" "$uuid" "$app/Contents/MacOS/$executable"; do
      /bin/sleep 0.25
    done
  ) &
  observer_pid=$!
fi
probe_status=0
run_helper --probe "$scratch" "$app" "http://$gateway:$port/" 2>"$scratch/launch-error" || probe_status=$?
/bin/cat "$scratch/launch-error" >&2
(( probe_status == 0 )) || exit "$probe_status"
stop_observer
trace "$scratch" 'post-alert-check'
check_guest_alerts "$scratch/alert-check"
stop_capture
if capture_is_ready "$scratch"; then
  capture_ready=true
fi
probe_response=false
if [[ "$capture_ready" == true ]] && wait_for_log_marker "$finished" &&
    probe_received_response "$gateway" "$port" < "$scratch/packets"; then
  probe_response=true
fi
stop_stream
result=$(<"$scratch/result")
trace "$scratch" "evidence-check capture_ready=$capture_ready probe_response=$probe_response"
if ! evidence=$(check_evidence "$result" "$ready" "$uuid" "$app/Contents/MacOS/$executable" \
    "$finished" "$probe_response" < "$scratch/log"); then
  /bin/cat "$scratch/error" >&2
  /bin/cat "$scratch/log-error" >&2
  if [[ "$capture_ready" != true ]]; then
    /bin/cat "$scratch/capture-error" >&2
  fi
  echo "Local Network gate failed: no qualifying evidence for $uuid during this run (alert denied, saved denial, or gateway TCP response with no alert)." >&2
  exit 1
fi
if ! save_evidence "$records" "$uuid" "$evidence"; then
  echo "Local Network gate failed: could not record evidence for $uuid at $records." >&2
  exit 1
fi
echo "Local Network gate passed: recorded $uuid after $evidence"
