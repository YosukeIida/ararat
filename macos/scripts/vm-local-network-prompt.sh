#!/bin/bash
set -euo pipefail

app=${1:-}
if [[ $# != 1 || ! -x "$app/Contents/MacOS/Ararat" || $(/usr/sbin/sysctl -n kern.hv_vmm_present 2>/dev/null) != 1 ]]; then
  echo 'Run in the test guest: bash vm-run-in-console.sh 150 /bin/bash vm-local-network-prompt.sh ABSOLUTE_PATH/Ararat.app' >&2
  exit 2
fi
launches=12
second_path=false
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
scratch=$(mktemp -d "${TMPDIR%/}/ararat-local-network-prompt.XXXXXX")
log_pid=
browser_pid=
trap 'for pid in $browser_pid $log_pid; do kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; done; rm -rf -- "$scratch"' EXIT

/usr/bin/log stream --info --style compact --predicate 'subsystem == "com.apple.networkextension" AND process IN {"nehelper", "UserEventAgent"}' > "$scratch/log" &
log_pid=$!

launch() {
  "$app/Contents/MacOS/Ararat" --ararat-check=tabs "--user-data-dir=$scratch/profile-$1" "--ararat-db=$scratch/$1.sqlite" \
    --use-mock-keychain --disable-features=SystemNotifications > "$scratch/check" 2>&1 &
  browser_pid=$!
  /usr/bin/perl -e '
    open my $executable, "<", "$ARGV[1]/Contents/MacOS/Ararat" or die $!;
    while (kill 0, $ARGV[0]) {
      exit 1 if (stat $executable)[3] > 1;
      select undef, undef, undef, 0.01;
    }' "$browser_pid" "$app" || second_path=true
  if ! wait "$browser_pid"; then
    browser_pid=
    /bin/cat "$scratch/check" >&2
    echo "Launch $1 failed." >&2
    exit 1
  fi
  browser_pid=
}

launch first
"$lsregister" -f "$app/Contents/Frameworks/Chromium Framework.framework/Versions/Current/Helpers/Chromium Helper (Aperitif).app"
/bin/sleep 2
mkdir -p "$scratch/Installed.app/Contents/MacOS"
cp /usr/bin/true "$scratch/Installed.app/Contents/MacOS/Installed"
/usr/bin/plutil -create xml1 "$scratch/Installed.app/Contents/Info.plist"
/usr/bin/plutil -insert CFBundleIdentifier -string "net.iodine2.ararat.vm-installed.$$" "$scratch/Installed.app/Contents/Info.plist"
/usr/bin/plutil -insert CFBundleExecutable -string Installed "$scratch/Installed.app/Contents/Info.plist"
/usr/bin/plutil -insert CFBundlePackageType -string APPL "$scratch/Installed.app/Contents/Info.plist"
"$lsregister" -f "$scratch/Installed.app"
/bin/sleep 5

for ((attempt = 1; attempt <= launches; attempt++)); do
  launch "$attempt"
done
"$lsregister" -u "$scratch/Installed.app"

if prompt=$(/usr/bin/grep -m 1 -E 'Found new path .* allowing a new prompt|Local network preference not yet set, prompting' "$scratch/log"); then
  printf 'macOS asked for Local Network permission again after it was answered:\n%s\n' "$prompt" >&2
  exit 1
fi
if [[ $second_path == true ]]; then
  echo 'Ararat hard-linked its executable, so macOS can see it at a path without the saved permission.' >&2
  exit 1
fi
blocked=$(/usr/bin/grep -c 'Got local network blocked notification' "$scratch/log" || true)
if (( blocked == 0 )); then
  echo 'Inconclusive: macOS did not check Local Network permission during the launches.' >&2
  exit 3
fi
echo "Passed: $launches launches, $blocked blocked connections, no new Local Network prompt."
