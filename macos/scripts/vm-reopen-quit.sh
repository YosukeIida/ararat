#!/bin/bash
set -euo pipefail

if [[ $# != 2 || ! -x "$1/Contents/MacOS/Ararat" || ! $2 =~ ^(seed|keyboard|dock|logout)$ ||
      $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 || $(id -un) != lume ]] || pgrep -x Ararat >/dev/null; then
    echo "Usage in an idle disposable VM: vm-reopen-quit.sh APP seed|keyboard|dock|logout" >&2
    exit 2
fi

app="$1/Contents/MacOS/Ararat"
export TMPDIR="$(cd "$TMPDIR" && pwd -P)/"
launch() {
    root=$(mktemp -d "${TMPDIR}ararat-media-store.XXXXXXXX")
    echo "Logs in $root"
    mkdir "$root/profile"
    "$app" "--user-data-dir=$root/profile" "--ararat-db=$root/workspace.sqlite" \
        --use-mock-keychain --disable-background-networking --noerrdialogs \
        "$@" >"$root/output" 2>&1 &
    pid=$!
}

seed=(--ararat-check=media-store --ararat-media-case=seed
      --disable-features=SystemNotifications,AsyncDns --enable-features=AraratProtectedMedia)
launch "${seed[@]}"
sleep 1.2
kill -SEGV "$pid"
status=0
wait "$pid" || status=$?
[[ $status == 139 ]]

if [[ $2 == seed ]]; then
    launch "${seed[@]}"
else
    launch
    echo "PID $pid. Use $2 only while Ararat asks to reopen windows. Confirm Quit Ararat if asked."
    echo "Discard the run if the prompt is absent. Do not answer the reopen prompt."
fi
for ((i=0; i<250; i++)); do
    kill -0 "$pid" 2>/dev/null || break
    sleep .1
done
if kill -0 "$pid" 2>/dev/null; then
    sample "$pid" 1 -file "$root/sample.txt" || true
    status=1
else
    status=0
    wait "$pid" || status=$?
fi
if [[ $2 != seed ]]; then
    /usr/bin/log show --last 1m --style compact --predicate "processIdentifier == $pid AND category == 'lifecycle'" |
        tee "$root/lifecycle"
    grep -q quit_termination_accepted "$root/lifecycle"
else
    grep -Fx '{"check":"media-store","case":"seed","ok":true}' "$root/output"
    grep -Fx 'ararat-teardown: main message loop returned' "$root/output"
fi
exit "$status"
