#!/bin/bash
set -euo pipefail

if [[ $# != 1 ]]; then
  echo 'Usage: bash vm-local-network-check.sh /path/to/staged/Ararat.app' >&2
  exit 2
fi
app=$1
cdhash=$(/usr/bin/codesign -dvvv "$app" 2>&1 | /usr/bin/sed -n 's/^CDHash=\([0-9a-f]\{40\}\)$/\1/p') || cdhash=
state="$HOME/Library/Application Support/Ararat VM Checks/Local Network"
if [[ -z "$cdhash" || ! -f "$state/$cdhash" ]]; then
  printf 'Local Network setup is missing for CDHash %s. In the guest console run:\n  bash %q %q\n' \
    "${cdhash:-unknown}" "$(dirname "$0")/vm-local-network-setup.sh" "$app" >&2
  exit 1
fi
