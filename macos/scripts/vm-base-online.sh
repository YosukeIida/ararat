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

if [[ $# -gt 1 || ( $# == 1 && $1 != /* ) ]]; then
  echo 'Usage: vm-base-online.sh [ABSOLUTE_SHARED_DIR]' >&2
  exit 2
fi

storage=${ARARAT_VM_STORAGE:?Set ARARAT_VM_STORAGE to the absolute path of the Lume store containing ararat-base}
[[ $storage == /* && -d $storage ]] || fail "Invalid Lume store: $storage"
config="$storage/ararat-base/config.json"
[[ -f $config ]] || fail "ararat-base is missing from $storage"
command -v gvproxy >/dev/null || fail 'gvproxy is missing: run this script in the repo devshell.'
command -v lsof >/dev/null || fail 'lsof is required to check Lume run locks.'

for config_path in "$storage"/ararat-*/config.json "$HOME"/.lume/ararat-*/config.json; do
  if vm_locked "$config_path"; then
    active=${config_path%/config.json}
    fail "Stop the active Ararat VM before booting ararat-base: ${active##*/}"
  fi
done

mac=$(jq -er '.macAddress | select(test("^([0-9a-f]{2}:){5}[0-9a-f]{2}$"))' "$config") ||
  fail "ararat-base has no MAC address in $config"
port=${ARARAT_BASE_SSH_PORT:-2232}
[[ $port =~ ^[0-9]+$ ]] || fail "Invalid ARARAT_BASE_SSH_PORT: $port"

dir=$(mktemp -d "${TMPDIR:-/tmp}/ararat-base-online.XXXXXX")
gateway=
cleanup() {
  [[ -n $gateway ]] && kill "$gateway" 2>/dev/null
  rm -rf -- "$dir"
}
trap cleanup EXIT

cat > "$dir/gvproxy.yaml" <<EOF
interfaces:
  vfkit: unixgram://$dir/net.sock
stack:
  mtu: 1500
  subnet: 192.168.128.0/24
  gatewayIP: 192.168.128.1
  gatewayMacAddress: 5a:94:ef:e4:0c:de
  dhcpStaticLeases:
    192.168.128.2: $mac
  forwards:
    127.0.0.1:$port: 192.168.128.2:22
EOF

gvproxy -config "$dir/gvproxy.yaml" > "$dir/gvproxy.log" 2>&1 &
gateway=$!
for _ in {1..50}; do
  [[ -S $dir/net.sock ]] && break
  kill -0 "$gateway" 2>/dev/null || fail "gvproxy exited: $(<"$dir/gvproxy.log")"
  sleep 0.2
done
[[ -S $dir/net.sock ]] || fail 'gvproxy did not create its socket.'

echo "Guest SSH: ssh -p $port lume@127.0.0.1"
shared=()
[[ $# == 1 ]] && shared=(--shared-dir "$1:ro")
LUME_TELEMETRY_ENABLED=false /Applications/lume.app/Contents/MacOS/lume run ararat-base --storage "$storage" --no-display \
  --network "gateway:$dir/net.sock" ${shared[@]+"${shared[@]}"}
