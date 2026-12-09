#!/bin/bash
set -euo pipefail

wait_for_status() {
  while (( SECONDS < deadline )) && [[ ! -f "$scratch/status" ]]; do
    /bin/sleep 0.2
  done
  /bin/cat "$scratch/stdout"
  /bin/cat "$scratch/stderr" >&2
  if [[ ! -f "$scratch/status" ]]; then
    if [[ -n "$trace_dir" ]]; then
      : > "$trace_dir/console-timeout"
      printf '%s console-timeout runner_pid=%s label=%s\n' "$(timestamp)" "$$" "$label" >> "$trace_dir/timeline"
    fi
    echo "Timed out waiting for the guest console command ($label)." >&2
    return 1
  fi
  return "$(<"$scratch/status")"
}

timestamp() {
  /usr/bin/perl -MTime::HiRes=time -e 'printf "%.6f", time'
}

if [[ $# == 1 && $1 == --self-test ]]; then
  scratch=$(mktemp -d)
  trap 'rm -rf -- "$scratch"' EXIT
  trace_dir=$scratch
  label=self-test
  deadline=$SECONDS
  : > "$scratch/stdout"
  : > "$scratch/stderr"
  if wait_for_status 2>"$scratch/diagnostics"; then
    echo 'Console self-test accepted a missing status.' >&2
    exit 1
  fi
  [[ -f "$trace_dir/console-timeout" ]]
  /usr/bin/grep -q 'console-timeout runner_pid=' "$trace_dir/timeline"
  /usr/bin/grep -q 'Timed out waiting for the guest console command' "$scratch/diagnostics"
  rm -- "$trace_dir/console-timeout"
  printf '23\n' > "$scratch/status"
  status=0
  wait_for_status || status=$?
  [[ $status == 23 && ! -e "$trace_dir/console-timeout" ]]
  echo 'Console runner self-test passed.'
  exit 0
fi

console_user=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser' | /usr/bin/awk '$1 == "Name" && $2 == ":" { print $3 }')
if [[ $# -lt 2 || ! $1 =~ ^[1-9][0-9]*$ || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ||
      "$console_user" != "$(id -un)" ]]; then
  echo 'Run as the test guest console user: bash vm-run-in-console.sh TIMEOUT_SECONDS COMMAND [ARGS...]' >&2
  exit 2
fi
deadline=$((SECONDS + $1))
shift
trace_dir=${ARARAT_CONSOLE_TRACE_DIR:-}

scratch=$(mktemp -d "${TMPDIR%/}/ararat-console.XXXXXX")
domain="gui/$(id -u)"
label="net.iodine2.ararat.vm-console.${scratch##*.}.$$"
loaded=false
cleanup() {
  if [[ $loaded == true ]]; then
    /bin/launchctl bootout "$domain/$label"
  fi
  rm -rf -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
: > "$scratch/stdout"
: > "$scratch/stderr"

# Why not launchctl asuser: it switches domains but leaves the SSH process responsible for capture.
/usr/bin/ruby -rjson -e '
  label, scratch, trace_dir, *command = ARGV
  puts JSON.generate(
    Label: label, RunAtLoad: true, WorkingDirectory: Dir.pwd,
    EnvironmentVariables: ENV.to_h.slice("HOME", "TMPDIR", "PATH"),
    StandardOutPath: "#{scratch}/stdout", StandardErrorPath: "#{scratch}/stderr",
    ProgramArguments: ["/bin/bash", "-c", %q{
      scratch=$1; trace_dir=$2; shift 2
      if [[ -n "$trace_dir" ]]; then
        timestamp() { /usr/bin/perl -MTime::HiRes=time -e "printf \"%.6f\", time"; }
        started=$(timestamp)
        "$@" &
        child=$!
        printf "%s open-start open_pid=%s\n" "$started" "$child" >> "$trace_dir/timeline"
        wait "$child"
        status=$?
        printf "%s open-return open_pid=%s status=%s\n" "$(timestamp)" "$child" "$status" >> "$trace_dir/timeline"
      else
        "$@"
        status=$?
      fi
      printf "%s\n" "$status" > "$scratch/status.tmp"
      /bin/mv "$scratch/status.tmp" "$scratch/status"
    }, label, scratch, trace_dir, *command]
  )
' "$label" "$scratch" "$trace_dir" "$@" > "$scratch/job.json"
/usr/bin/plutil -convert xml1 -o "$scratch/$label.plist" "$scratch/job.json"
/bin/launchctl bootstrap "$domain" "$scratch/$label.plist"
loaded=true
wait_for_status
