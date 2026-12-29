#!/bin/bash
set -euo pipefail

if [[ $# != 1 || ! -x "$1/Contents/MacOS/Ararat" ||
      $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 || $(id -un) != lume ]]; then
    echo "Usage in the disposable VM: vm-media-store.sh APP" >&2
    exit 2
fi
app="$1/Contents/MacOS/Ararat"
export TMPDIR="$(cd "$TMPDIR" && pwd -P)/"

run_case() {
    local step=$1 profile=${2:-profile} status
    local features=(--disable-features=SystemNotifications,AsyncDns --enable-features=AraratProtectedMedia)
    if [[ $step == disabled ]]; then
        features=(--disable-features=SystemNotifications,AsyncDns,AraratProtectedMedia)
    fi
    set +e
    "$app" --ararat-check=media-store "--ararat-media-case=$step" \
        "--user-data-dir=$root/$profile" "--ararat-db=$root/workspace.sqlite" \
        --use-mock-keychain --disable-background-networking --noerrdialogs "${features[@]}" 2>&1 |
        grep -E -e '^\{"check":"media-store","case":"[a-z]+","ok":(true|false)\}$' \
            -e '^ararat-trace: media-store (checkpoint=[a-z]+|stage=(open|playing|clearall|reset|stores|records))$' \
            -e '^ararat-teardown: (finish entered passed=[01]|quit entered ui_ready=[01]|AttemptExit posted=[01]|AttemptExit entered|main message loop returned|ChromeMain returned=-?[0-9]+)$' \
            -e '^ararat-teardown: trying=[01] shutdown=[01] \{registered_count_=[0-9]+, restart_allowed_count_=[0-9]+, KeepAlives=\[[A-Z0-9_ (),]*\]\}$' > "$root/$step.out"
    status=${PIPESTATUS[0]}
    set -e
    case "$step" in
        intent|pending|marked|removed)
            [[ $status == 137 ]]
            grep -Fxq "ararat-trace: media-store checkpoint=$step" "$root/$step.out" ;;
        *)
            if [[ $status != 0 ]] || ! grep -Fxq "{\"check\":\"media-store\",\"case\":\"$step\",\"ok\":true}" "$root/$step.out"; then
                echo "media-store $step failed (exit $status)" >&2
                cat "$root/$step.out" >&2
                return 1
            fi ;;
    esac
    echo "media-store $step passed"
}

fixture() {
    root=$(mktemp -d "${TMPDIR}ararat-media-store.XXXXXXXX")
    mkdir "$root/profile"
}

fixture
run_case unused
for scenario in clear immediate busy queued clearall failure live reuse legacy lost disabled stalled timeout intent pending marked removed; do
    fixture
    run_case seed
    cp "$root/profile/Local State" "$root/Local State"
    case "$scenario" in
        clear)
            cp -R "$root/profile" "$root/copy"
            run_case copy copy ;;
        reuse)
            mv "$root/profile/Profile 1" "$root/retired"
            mkdir "$root/profile/Profile 1" ;;
        legacy)
            /usr/bin/ruby -rjson - "$root/profile/Local State" <<'RUBY'
path = ARGV.fetch(0)
state = JSON.parse(File.read(path))
ararat = state.fetch("ararat")
old = ararat.fetch("protected_media").values.find { |row| row["profile"] == "Profile 1" }
deletion = { "marked" => true, "identity" => old.fetch("identity") }
ararat["profile_deletions"] = { "Profile 1" => deletion, "Default" => deletion }
File.write(path, JSON.generate(state))
RUBY
            ;;
        lost|disabled|stalled)
            printf '{' > "$root/profile/Local State" ;;
    esac
    run_case "$scenario"
    if [[ $scenario == pending ]]; then
        origin=$root
        fixture
        cp "$origin/Local State" "$root/Local State"
        cp -R "$origin/profile" "$root/copy"
        run_case copy copy
        root=$origin
    fi
    case "$scenario" in
        disabled)
            run_case lost ;;
        intent|pending|marked|removed)
            cp "$root/profile/Local State" "$root/Local State"
            run_case verify ;;
    esac
done

fixture
run_case seed
cp "$root/profile/Local State" "$root/Local State"
/usr/bin/ruby "$(dirname "$0")/vm-media-fixture.rb" "$root" &
server=$!
trap ': > "$root/closed"; wait "$server"' EXIT
for ((attempt = 0; attempt < 100; attempt++)); do
    [[ ! -S "$root/hls" ]] || break
    sleep 0.1
done
[[ -S "$root/hls" ]]
run_case cache
: > "$root/closed"
trap - EXIT
wait "$server"
