#!/bin/bash
set -euo pipefail

fail() {
  printf '%s\n' "$*" >&2
  exit 1
}

if [[ $# != 2 || ! $1 =~ ^(start|stop)$ || ! $2 =~ ^[a-z0-9]+(-[a-z0-9]+)*$ ]]; then
  echo 'Usage: vm-unit.sh start|stop <unit>' >&2
  exit 2
fi
unit=$2
case "$unit" in
  base|test|secretary) fail "Reserved unit name: $unit" ;;
esac

storage=${ARARAT_VM_STORAGE:?Set ARARAT_VM_STORAGE to the absolute path of the Lume store containing ararat-base}
[[ $storage == /* && -d $storage ]] || fail "Invalid Lume store: $storage"
vm="ararat-$unit"
vm_dir="$storage/$vm"
marker="$vm_dir/.ararat-vm-unit"
share="$HOME/ararat-vm-share"
export LUME_TELEMETRY_ENABLED=false
umask 077

exec 9>>"$HOME/.ararat-vm-unit.lock"
/usr/bin/lockf -t 0 9 || fail 'Another vm-unit.sh operation is in progress.'

if [[ $1 == stop ]]; then
  if [[ -e $vm_dir || -L $vm_dir ]]; then
    [[ ! -L $vm_dir && -f $marker && ! -L $marker ]] || fail "$vm is not a disposable clone created by vm-unit.sh."
    status=$(lume get "$vm" --storage "$storage" --format json |
      jq -er --arg vm "$vm" 'select(length == 1 and .[0].name == $vm) | .[0].status | strings')
    if [[ $status != stopped ]]; then
      lume stop "$vm" --storage "$storage" || fail "Failed to stop $vm. The clone and share files were kept."
    fi
    lume delete "$vm" --storage "$storage" --force
  fi
  for file in "$share/$unit."*; do
    if [[ -f $file || -L $file ]]; then
      rm -- "$file"
    fi
  done
  exit 0
fi

active=$(lume ls --format json |
  jq -er '[.[] | select((.name | startswith("ararat-")) and .status != "stopped") | .name] | join(", ")')
[[ -z $active ]] || fail "Stop the active Ararat VM before starting $vm: $active"
[[ ! -e $vm_dir && ! -L $vm_dir ]] || fail "$vm already exists. Run vm-unit.sh stop $unit before retrying."
for lease in "$storage"/ararat-*/.ararat-vm-unit; do
  # Lume can report a detached VM as stopped before its VNC session exists.
  if [[ -f $lease ]]; then
    other=${lease%/*}
    fail "Run vm-unit.sh stop ${other##*/ararat-} before starting $vm."
  fi
done

identity="$HOME/.config/herdr-agent-team/ararat/design/ararat-base-machine-identifier.json"
jq -e --slurpfile recorded "$identity" '
  $recorded == [.machineIdentifier] and (.machineIdentifier | type == "string" and length > 0)
' "$storage/ararat-base/config.json" >/dev/null || fail "Record the stopped base identity in $identity."
command -v uv >/dev/null
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
mkdir -p -- "$share"
lume clone ararat-base "$vm" --source-storage "$storage" --dest-storage "$storage"
touch "$marker"
config_tmp=$(mktemp "$vm_dir/.config.XXXXXX")
trap 'rm -f -- "$config_tmp"' EXIT
jq --slurpfile recorded "$identity" '.machineIdentifier = $recorded[0]' "$vm_dir/config.json" > "$config_tmp"
mv -- "$config_tmp" "$vm_dir/config.json"

lume run "$vm" --storage "$storage" --no-display --detach --shared-dir "$share" 9>&-
deadline=$((SECONDS + 90))
until lume ssh --storage "$storage" --timeout 5 "$vm" \
  'test "$(/usr/bin/stat -f %Su /dev/console)" = lume &&
   /usr/sbin/scutil <<< "show State:/Users/ConsoleUser" | /usr/bin/grep -q "kCGSessionLoginDoneKey : TRUE"' \
  >/dev/null 2>&1; do
  (( SECONDS < deadline )) || fail "Timed out waiting for the lume console. Clean up with vm-unit.sh stop $unit."
  sleep 2
done
# The clone wakes with the base's shutdown clock; a time sync during the suite would jump guest timeouts.
lume ssh --storage "$storage" --timeout 20 "$vm" "sudo -n /bin/date -u $(date -u +%m%d%H%M%Y.%S)" >/dev/null ||
  fail "Failed to set the guest clock. Clean up with vm-unit.sh stop $unit."
guest_now=$(lume ssh --storage "$storage" --timeout 20 "$vm" '/bin/date -u +%s' | tr -d '\r' | tail -n 1)
[[ $guest_now =~ ^[0-9]+$ ]] && (( guest_now - $(date -u +%s) < 10 && $(date -u +%s) - guest_now < 10 )) ||
  fail "Guest clock is not within 10 s of the host. Clean up with vm-unit.sh stop $unit."
if ! uv run --script "$scripts/vm-display-preflight.py" --vm "$vm" --storage "$storage"; then
  fail "Display preflight failed. Clean up with vm-unit.sh stop $unit."
fi
