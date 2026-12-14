#!/bin/bash
set -euo pipefail

fail() {
  printf '%s\n' "$*" >&2
  exit 1
}

vm_locked() {
  local output status
  [[ -f $1 ]] || return 1
  if output=$(lsof -t "$1" 2>&1); then
    return 0
  else
    status=$?
  fi
  [[ $status == 1 && -z $output ]] && return 1
  fail "Cannot check the run lock for $1 (lsof exited $status)${output:+: $output}"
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
config="$vm_dir/config.json"
lease="$storage/.$vm.vm-unit"
cleanup="Clean up with vm-unit.sh stop $unit."
retry="Retry with vm-unit.sh stop $unit."
share="$HOME/ararat-vm-share"
export LUME_TELEMETRY_ENABLED=false
umask 077

exec 9>>"$HOME/.ararat-vm-unit.lock"
/usr/bin/lockf -t 0 9 || fail 'Another vm-unit.sh operation is in progress.'
command -v lsof >/dev/null || fail 'lsof is required to check Lume run locks.'

if [[ $1 == stop ]]; then
  if [[ -e $lease || -L $lease ]]; then
    [[ -f $lease && ! -L $lease ]] || fail "Invalid lease: $lease"
  fi
  if [[ -e $vm_dir || -L $vm_dir ]]; then
    [[ -d $vm_dir && ! -L $vm_dir && -f $lease ]] || fail "$vm is not a disposable clone created by vm-unit.sh."
    if vm_locked "$config"; then
      lume stop "$vm" --storage "$storage" || fail "Failed to stop $vm. $retry"
      deadline=$((SECONDS + 30))
      while vm_locked "$config"; do
        (( SECONDS < deadline )) || fail "Timed out waiting for $vm to release its run lock. $retry"
        sleep 1
      done
    fi
    if [[ -e $config && ( -e $vm_dir/.provisioning || ( -e $vm_dir/disk.img && -e $vm_dir/nvram.bin ) ) ]]; then
      lume delete "$vm" --storage "$storage" --force || fail "Failed to delete $vm. $retry"
    else
      # Lume delete rejects directories left uninitialized by a failed copy.
      rm -rf -- "$vm_dir" || fail "Failed to remove the incomplete clone $vm. $retry"
    fi
  fi
  for file in "$share/$unit."*; do
    if [[ -f $file || -L $file ]]; then
      rm -- "$file" || fail "Failed to remove $file. $retry"
    fi
  done
  rm -f -- "$lease" || fail "Failed to remove $lease. $retry"
  exit 0
fi

for config_path in "$storage"/ararat-*/config.json "$HOME"/.lume/ararat-*/config.json; do
  if vm_locked "$config_path"; then
    active=${config_path%/config.json}
    fail "Stop the active Ararat VM before starting $vm: ${active##*/}"
  fi
done
for pending in "$storage"/.ararat-*.vm-unit; do
  if [[ -e $pending || -L $pending ]]; then
    other=${pending##*/.ararat-}
    fail "Run vm-unit.sh stop ${other%.vm-unit} before starting $vm."
  fi
done
[[ ! -e $vm_dir && ! -L $vm_dir ]] || fail "$vm already exists without a vm-unit.sh lease."

identity="$HOME/.config/herdr-agent-team/ararat/design/ararat-base-machine-identifier.json"
jq -e --slurpfile recorded "$identity" '
  $recorded == [.machineIdentifier] and (.machineIdentifier | type == "string" and length > 0)
' "$storage/ararat-base/config.json" >/dev/null || fail "Record the stopped base identity in $identity."
command -v uv >/dev/null
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
mkdir -p -- "$share"
(set -o noclobber; : > "$lease") || fail "Failed to create the lease for $vm. $cleanup"
lume clone ararat-base "$vm" --source-storage "$storage" --dest-storage "$storage" ||
  fail "Failed to clone ararat-base as $vm. $cleanup"
config_tmp=$(mktemp "$vm_dir/.config.XXXXXX") || fail "Failed to create a temporary config for $vm. $cleanup"
trap 'rm -f -- "$config_tmp"' EXIT
jq --slurpfile recorded "$identity" '.machineIdentifier = $recorded[0] | .macAddress = "12:a8:f2:c6:5f:be"' "$config" > "$config_tmp" ||
  fail "Failed to set the machine identifier for $vm. $cleanup"
mv -- "$config_tmp" "$config" || fail "Failed to install the config for $vm. $cleanup"

lume run "$vm" --storage "$storage" --no-display --detach --audio-device null-output --shared-dir "$share" 9>&- ||
  fail "Failed to start $vm. $cleanup"
deadline=$((SECONDS + 90))
until lume ssh --storage "$storage" --timeout 5 "$vm" \
  'test "$(/usr/bin/stat -f %Su /dev/console)" = lume &&
   /usr/sbin/scutil <<< "show State:/Users/ConsoleUser" | /usr/bin/grep -q "kCGSessionLoginDoneKey : TRUE"' \
  >/dev/null 2>&1; do
  (( SECONDS < deadline )) || fail "Timed out waiting for the lume console. $cleanup"
  sleep 2
done
# The clone wakes with the base's shutdown clock; a time sync during the suite would jump guest timeouts.
lume ssh --storage "$storage" --timeout 20 "$vm" "sudo -n /bin/date -u $(date -u +%m%d%H%M%Y.%S)" >/dev/null ||
  fail "Failed to set the guest clock. $cleanup"
guest_now=$(lume ssh --storage "$storage" --timeout 20 "$vm" '/bin/date -u +%s' | tr -dc '0-9') ||
  fail "Failed to read the guest clock. $cleanup"
[[ $guest_now =~ ^[0-9]+$ ]] && (( guest_now - $(date -u +%s) < 10 && $(date -u +%s) - guest_now < 10 )) ||
  fail "Guest clock is not within 10 s of the host. $cleanup"
if ! uv run --script "$scripts/vm-display-preflight.py" --vm "$vm" --storage "$storage"; then
  fail "Display preflight failed. $cleanup"
fi
