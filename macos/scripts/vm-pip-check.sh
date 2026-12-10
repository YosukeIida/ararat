#!/bin/bash
set -euo pipefail
if [[ $# != 1 || ! -x $1/Contents/MacOS/Ararat ]]; then
  echo 'Usage: vm-pip-check.sh /path/to/Ararat.app' >&2
  exit 2
fi
fixture=$(cd "$(dirname "$0")/pip-fixture" && pwd)
test -s "$fixture/index.html" && test -s "$fixture/clip.webm" || exit 2
run=$(mktemp -d "${TMPDIR:-/tmp}/ararat-pip.XXXXXX")
mkdir "$run/home"
echo "PiP evidence: $run" >&2
TMPDIR="$run" ARARAT_PIP_FIXTURE="$fixture/index.html" CFFIXED_USER_HOME="$run/home" "$1/Contents/MacOS/Ararat" \
  --ararat-screen=pip --use-mock-keychain --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite" \
  > "$run/stdout" 2> "$run/stderr"
jq -Rse 'split("\n") | map(fromjson? | select(.screen == "pip")) |
  length == 1 and .[0].ok == true and .[0].stock_browsers == 0' "$run/stdout"
