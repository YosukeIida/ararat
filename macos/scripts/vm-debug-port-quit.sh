#!/bin/bash
set -euo pipefail
if [[ $# != 1 || ! -x $1/Contents/MacOS/Ararat ]]; then
  echo 'Usage: vm-debug-port-quit.sh /path/to/Ararat.app' >&2
  exit 2
fi
run=$(mktemp -d "${TMPDIR:-/tmp}/ararat-port-quit.XXXXXX")
mkdir "$run/home"
echo "Debugging port quit evidence: $run" >&2
status=0
CFFIXED_USER_HOME="$run/home" /usr/bin/perl -e 'alarm 120; exec @ARGV' "$1/Contents/MacOS/Ararat" \
  --ararat-screen=quit --ararat-quit-confirm-check --remote-debugging-port=9333 \
  --disable-features=SystemNotifications --use-mock-keychain \
  --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite" \
  > "$run/stdout" 2> "$run/stderr" || status=$?
grep -q '^DevTools listening on ' "$run/stderr"
jq -Rse 'split("\n") | map(fromjson? | select(.screen == "quit")) |
  length == 1 and (.[0] | .ok == true and .quit_confirmation_panels == [true, true, true])' "$run/stdout"
exit "$status"
