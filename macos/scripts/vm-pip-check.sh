#!/bin/bash
set -euo pipefail
if [[ $# != 1 || ! -x $1/Contents/MacOS/Ararat ]]; then
  echo 'Usage: vm-pip-check.sh /path/to/Ararat.app' >&2
  exit 2
fi
fixture=$(cd "$(dirname "$0")/pip-fixture" && pwd)
variant=${ARARAT_PIP_VARIANT:-video-only}
case "$variant" in
  video-only) clip=video-only.webm ;;
  av) clip=clip.webm ;;
  *) echo "Unknown PiP fixture variant: $variant" >&2; exit 2 ;;
esac
test -s "$fixture/index.html" && test -s "$fixture/$clip" || exit 2
run=$(mktemp -d "${TMPDIR:-/tmp}/ararat-pip.XXXXXX")
mkdir "$run/home"
echo "PiP evidence: $run" >&2
TMPDIR="$run" ARARAT_PIP_VARIANT="$variant" ARARAT_PIP_FIXTURE="$fixture/index.html" CFFIXED_USER_HOME="$run/home" "$1/Contents/MacOS/Ararat" \
  --ararat-screen=pip --use-mock-keychain --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite" \
  > "$run/stdout" 2> "$run/stderr"
jq -Rse --arg variant "$variant" 'split("\n") | map(fromjson? | select(.screen == "pip")) |
  length == 1 and (.[0] |
    .ok == true and .stock_browsers == 0 and .variant == $variant and
    (.video.opener | type == "string") and .back_to_tab == .video.opener and
    (.tucked | type == "string") and .tucked != .restored and .restored == .before_minimize and
    (.auto_checked | .entries == (if $variant == "av" then 1 else 0 end) and .exits == .entries) and
    ($variant != "av" or .automatic.opener == .video.opener))' "$run/stdout"
