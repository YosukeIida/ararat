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
    (.video.window_number | type == "number") and .restored_video.window_number == .video.window_number and
    (.restored_video.different_pixels | type == "number" and . > 0) and
    ([.controls_layout[].name] | contains(["Next track", "Skip Ad", "Live Caption"])) and
    .controls_nexttrack.nexttrack == 1 and .controls_skipad.skipad == 1 and
    .caption_open_next_track.enabled == false and .caption_closed_next_track.enabled == true and
    ($variant != "av" or (.occlusion_audible == true and .private_departure_audible == true and
      .normal_departure_audible == true and .occluded.entries == 0 and .occluded.visibility == "hidden" and
      .private_ask.entries == 0 and .private_ask.visibility == "hidden")) and
    (.auto_checked | .entries == (if $variant == "av" then 1 else 0 end) and .exits == .entries) and
    ($variant != "av" or .automatic.opener == .video.opener))' "$run/stdout"
