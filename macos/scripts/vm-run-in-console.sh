#!/bin/bash
set -euo pipefail

console_user=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser' | /usr/bin/awk '$1 == "Name" && $2 == ":" { print $3 }')
if [[ $# -lt 2 || ! $1 =~ ^[1-9][0-9]*$ || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ||
      "$console_user" != "$(id -un)" ]]; then
  echo 'Run as the test guest console user: bash vm-run-in-console.sh TIMEOUT_SECONDS COMMAND [ARGS...]' >&2
  exit 2
fi
deadline=$((SECONDS + $1))
shift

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
  label, scratch, *command = ARGV
  puts JSON.generate(
    Label: label, RunAtLoad: true, WorkingDirectory: Dir.pwd,
    EnvironmentVariables: ENV.to_h.slice("HOME", "TMPDIR", "PATH"),
    StandardOutPath: "#{scratch}/stdout", StandardErrorPath: "#{scratch}/stderr",
    ProgramArguments: ["/bin/bash", "-c", %q{
      scratch=$1; shift
      "$@"
      printf "%s\n" "$?" > "$scratch/status.tmp"
      /bin/mv "$scratch/status.tmp" "$scratch/status"
    }, label, scratch, *command]
  )
' "$label" "$scratch" "$@" > "$scratch/job.json"
/usr/bin/plutil -convert xml1 -o "$scratch/$label.plist" "$scratch/job.json"
/bin/launchctl bootstrap "$domain" "$scratch/$label.plist"
loaded=true
while (( SECONDS < deadline )) && [[ ! -f "$scratch/status" ]]; do
  /bin/sleep 0.2
done
/bin/cat "$scratch/stdout"
/bin/cat "$scratch/stderr" >&2
if [[ ! -f "$scratch/status" ]]; then
  echo "Timed out waiting for the guest console command ($label)." >&2
  exit 1
fi
exit "$(<"$scratch/status")"
