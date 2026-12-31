# Local Network permission for VM checks

In the test VM, the VM runner answers new Ararat Local Network prompts
with **Don't Allow**. The browser fixtures use loopback and data URLs. A
different executable can prompt again even with the same bundle ID and
signing certificate.

## Prepare the test base once

1. On the host, build the helper with an ad-hoc signature using
   `bash macos/scripts/build-vm-local-network-helper.sh OUTPUT_DIR -`.
   Copy the bundle into the guest, re-sign it with `ararat-test-sign`, and install it at
   `/Applications/Ararat VM Local Network Setup.app`.
   The gate checks the helper's bundle ID and signing certificate.
   If a new base image creates a new `ararat-test-sign` certificate, update the
   pinned leaf certificate hash in `macos/scripts/vm-local-network-setup.sh`.
2. Sign in as the usual test user in the guest's VNC console. In
   **System Settings → Privacy & Security → Accessibility**, add the helper
   with **+** and turn it on.
3. In **System Settings → Privacy & Security → Accessibility** and in
   **Screen & System Audio Recording**, add a dev bundle (`net.iodine2.ararat`)
   built on the host with `ARARAT_SIGNING_IDENTITY` set to the Developer ID
   Application identity, and turn it on in both. Checks that post HID events
   need the Accessibility grant. If either list already holds
   `net.iodine2.ararat` from another signature, first run
   `sudo tccutil reset Accessibility net.iodine2.ararat` and
   `sudo tccutil reset ScreenCapture net.iodine2.ararat` in the guest: **+** on
   a bundle ID that is already listed keeps the old code requirement, and the
   checks then fail at `CGPreflightPostEventAccess` and at screen capture.
   The grant follows the team's designated requirement, so later
   Developer ID builds keep it. The guest does not re-sign the bundle, because
   re-signing would drop the entitlements its provisioning profile allows, and
   the runner rejects an ad-hoc bundle. Screen capture by runners started with
   `vm-run-in-console.sh` relies on this grant. Preserve the configured guest
   disk and the `ararat-test-sign` identity across test runs.
4. Turn off screen lock for the test user. In the base guest, run
   `bash vm-local-network-setup.sh --prepare-console` as `lume` after staging it
   beside `vm-run-in-console.sh`. The command disables the screen saver and
   verifies that the screen saver and screen lock are both off.
5. Let `lume` set the clock without a password: install
   `/etc/sudoers.d/ararat-date` with mode 0440 containing
   `lume ALL=(root) NOPASSWD: /bin/date`. A clone boots with the clock the
   base had at shutdown, and `vm-unit.sh start` sets it to the host's time
   before the suite runs.
6. Install Cua Driver so an agent can drive guest apps through Accessibility.
   The guest cannot reach the internet, so copy the app from the host's
   `cua-driver` cask. On the host, zip it into a share and boot the base with it:

   ```sh
   ditto -c -k --keepParent "$(brew --prefix)/Caskroom/cua-driver/VERSION/cua-driver-rs-VERSION-darwin-arm64/CuaDriver.app" SHARE/CuaDriver.zip
   lume run ararat-base --storage "$ARARAT_VM_STORAGE" --no-display --shared-dir SHARE:ro
   ```

   In the guest, as `lume`, install it with telemetry off and open the grant flow:

   ```sh
   ditto -x -k "/Volumes/My Shared Files/SHARE_NAME/CuaDriver.zip" /tmp/cua
   ditto /tmp/cua/CuaDriver.app /Applications/CuaDriver.app && rm -rf /tmp/cua
   xattr -dr com.apple.quarantine /Applications/CuaDriver.app
   mkdir -p ~/.local/bin ~/.cua-driver
   ln -sf /Applications/CuaDriver.app/Contents/MacOS/cua-driver ~/.local/bin/cua-driver
   printf '{"telemetry_enabled": false}\n' > ~/.cua-driver/config.json
   caffeinate -u -t 2; open -a /Applications/CuaDriver.app --args permissions grant
   ```

   Grant the permissions from the host through the guest's VNC console with
   `cua-driver permissions vnc shot FILE` and `cua-driver permissions vnc click X Y --label "WHAT IT APPROVES"` (a click
   without `--label` is refused),
   with `CUA_VNC_SERVER=127.0.0.1:PORT` and `CUA_VNC_PASSWORD` taken from `lume ls`.
   For **Accessibility**, follow the prompt to System Settings, turn on CuaDriver
   and enter the guest password. For **Screen & System Audio Recording**,
   CuaDriver is not listed: add it with **+** by clicking through Macintosh HD →
   Applications → CuaDriver (a typed path is not accepted), then **Quit & Reopen**.
   `cua-driver permissions status` must report both on.

   The daemon does not start at login in a clone. Run
   `open -a /Applications/CuaDriver.app --args serve --dangerously-bypass-approvals`
   before `cua-driver call`, and pass the same `session` to every call, because
   element tokens belong to a session. The flag starts the daemon in
   `unrestricted` mode, which can type into password, privacy and Gatekeeper
   prompts in the disposable guest; `--permission-mode unrestricted` alone does
   not start it. `cua-driver status` reports the mode. Keep the host's Cua Driver
   in `standard` mode.
7. Keep the guest display at 1920×1080 at 1x. The checks measure window frames
   against that screen, and the display preflight waits up to 30 seconds for it
   and then fails. The guest display gets a new UUID on every boot, so macOS
   treats it as a new display and applies its default, which on macOS 27.2.1 is
   960×540 at 2x; a saved mode does not survive. A login agent sets the mode on
   every boot instead. On the host, compile the setter with
   `swiftc -O -target arm64-apple-macos14.0 macos/scripts/vm-display-mode.swift -o SHARE/vm-display-mode`.
   In the guest, copy it to `~/.local/bin/ararat-vm-display-mode`, write
   `~/Library/LaunchAgents/net.iodine2.ararat.vm-display-mode.plist` with that
   program, `RunAtLoad` and its output in `/tmp/ararat-vm-display-mode.log`, and
   load it with `sudo launchctl bootstrap gui/501 PLIST`. macOS shows an
   **App Background Activity** notice once, in the base only.

## Update `ararat-base`

Keep `ararat-base` stopped between maintenance sessions. Run at most one
Ararat VM at a time, including the base.
Every clone uses the base `machineIdentifier` to prevent macOS from opening
the Apple Account setup screen again. Finish the active test run before
booting the base.

1. Set `ARARAT_VM_STORAGE` to the absolute path of the Lume store on the
   external APFS volume, such as `/Volumes/PRO-G40/lume`. As `vm-unit.sh start`
   does, run `lsof -t` on each existing config matched by
   `"$ARARAT_VM_STORAGE"/ararat-*/config.json` or `"$HOME"/.lume/ararat-*/config.json`.
   A PID indicates a VM holding a Lume run lock, including during boot.
   Proceed only when every check exits with status 1 and produces no output.
   Then run
   `lume run ararat-base --storage "$ARARAT_VM_STORAGE" --no-display`.
   A macOS update needs the internet, which the Lume NAT cannot reach while
   Cloudflare WARP runs on the host: Internet Sharing does not NAT the VM subnet
   onto WARP's tunnel, and WARP rejects the untranslated packets. For an update,
   boot the base with `macos/scripts/vm-base-online.sh [SHARED_DIR]` in the repo
   devshell instead. It routes the guest through gvproxy, a user-mode gateway
   whose connections are host sockets that WARP carries, and forwards guest SSH
   to `127.0.0.1:2232` (`ARARAT_BASE_SSH_PORT`); `lume ssh` cannot reach the
   guest this way. Clones keep the NAT and stay offline.
2. Update macOS or the test prerequisites in the guest. For a macOS update,
   share the folder holding the `InstallAssistant.pkg` of the target version
   from the Apple software catalog, then in the guest run
   `sudo installer -pkg InstallAssistant.pkg -target /` and the app's
   `Contents/Resources/startosinstall --agreetolicense --nointeraction --forcequitapps --user lume --stdinpass`
   with `lume` on standard input. The guest restarts into the new version; the
   TCC grants, the `ararat-test-sign` identity, the helper and the display login
   agent survive. Before the first clone
   and after maintenance, remove old Ararat test scratch directories under
   `/private/var/folders`, `~/ararat-favicons-*`, and old test results in `~/results`
   from the guest. Preserve system data under `/private/var/folders`.
3. Stop the base from another host shell with
   `lume stop ararat-base --storage "$ARARAT_VM_STORAGE"`. After it stops, record its
   `machineIdentifier` in the host design directory.

   ```sh
   identity="$HOME/.local/share/ararat-dev/design/ararat-base-machine-identifier.json"
   mkdir -p "${identity%/*}"
   jq -e '.machineIdentifier | select(type == "string" and length > 0)' \
     "$ARARAT_VM_STORAGE/ararat-base/config.json" > "$identity.new" &&
     mv -- "$identity.new" "$identity"
   ```

## Run the checks

Run `swift build -c release --package-path macos` before `bundle-app.sh`. The script only packages the app and can sign an older Swift build if you skip this step.

With `ARARAT_VM_STORAGE` exported in the host shell, run
`macos/scripts/vm-unit.sh start <unit>`. It clones `ararat-base` on the same
volume and restores the recorded identity before booting `ararat-<unit>`
with `~/ararat-vm-share` mounted. After `lume` logs in, it runs the display
preflight. Before cloning, `start` creates the lease
`$ARARAT_VM_STORAGE/.ararat-<unit>.vm-unit`. Run the suite after `start`
succeeds, passing the clone name to the runner as `ARARAT_TEST_VM=ararat-<unit>`.
The clone's first boot serves as the fresh boot for the suite.

For a separate preflight, pass the VM name and storage. The optional host
command after `--` runs only when the preflight passes.

```sh
uv run --script macos/scripts/vm-display-preflight.py \
  --vm ararat-example --storage "$ARARAT_VM_STORAGE" -- /bin/zsh RUNNER [ARGS...]
```

The preflight logs the specified VM's boot time and checks that `lume` is
logged in on the active console. The signed helper checks for alerts before
console setup and again after the temporary marker changes from red to blue.
The host opens a VNC connection for each frame capture and must see both
colors in order. A frozen display stops the suite even if SSH works.
Host-side capture requires no Screen Recording permission. Run with
`--self-test` to verify frame detection and failure reporting without a guest.

The runners `guest-u16matrix.sh` and `guest-exitchecks.sh` are not in this
repository; they live in `~/.local/share/ararat-dev/design/vm/`. Start
each from SSH through `vm-run-in-console.sh`, staged beside
`vm-local-network-setup.sh` because `osascript` and `open` under SSH can prompt
for screen access on behalf of `sshd-session`. The gate selects the helper CLI
from `CFBundleVersion` after verifying the bundle's signature.
The existing base helper (version 1) can stay installed. Use step 1 to build
and install version 2 for the features below. A helper built from `16672b2b`
has the version 2 CLI in a bundle stamped version 1 and needs a rebuild.
When the gate stops on a system alert, dismiss it in the guest console before
retrying. An immediate rerun with the same build after the helper answers a
live alert remains unverified.

Run the PiP check in the guest with `bash vm-run-in-console.sh 120 /bin/bash vm-pip-check.sh /path/to/Ararat.app`, with `pip-fixture/` beside `vm-pip-check.sh`.

The console runner caps each on-screen alert check at 10 seconds and each
Local Network probe at 60 seconds with either helper. The probe allowance
includes 20 seconds for launch and console overhead, 25 for prompt search,
5 for the prompt to close after **Don't Allow**, and 5 each for normal and
forced browser termination. Version 1 uses its compiled-in phase durations
and waits for the prompt, the search deadline, or browser exit. Version 2
accepts the four phase budgets from the gate and can end the search when the
gate finds a UUID-matched denial or a gateway TCP reply. The gate checks for
alerts and validates the evidence before writing the executable UUID record
with either helper.
The 10-second alert check budget and the 20-second launch allowance are
unmeasured. Use the version 2 timeline to check both on the next clone run.

For each Local Network gate invocation, `vm-u16matrix.sh` verifies that the
guest's IPv4 gateway belongs to a host bridge. The host listener binds that
address, selects an available port, and passes the port to the guest as
`ARARAT_LOCAL_NETWORK_PROBE_PORT`. The listener accepts and closes TCP
connections. It stops when the gate returns or the runner exits. The gate's
console command has a 130-second limit, the SSH call has a 140-second limit,
and the listener has a 150-second limit. The gate can use a SYN-ACK matching
the captured SYN as evidence when there is no Local Network alert. With a listening port,
the probe can complete without relying on a reset from a closed port. A
manual run without a supplied port selects a random high port in the guest.

On failure the gate keeps the guest attempt directory and prints its absolute
path. It records each stage reached before the failure.

- `metadata` records the guest boot time, helper bundle version and executable
  SHA-256, browser executable UUID, route and probe port, and pre-launch
  gate-record and `nehelper` UUID-cache state. Gate-record statuses 0, 1, and 2
  mean valid, missing, and invalid. A cache match reports a UUID string or key
  in the plist. It does not establish a denial.
- `timeline` records timestamped probe, console, log-marker, capture and
  validation events. Version 2 also records browser PID and helper phase events.
  `result`, `error` and `launch-error` record the helper and launcher output.
- `pre-alert-check/` and `alert-check/` contain the before and after
  screen-check results, errors and timelines. `log` and `log-error` contain the
  live system log and its stderr. `packets` contains timestamped TCP packet lines
  when capture started. `capture-error` contains capture diagnostics.

Set `ARARAT_LOCAL_NETWORK_DIAGNOSTICS_DIR` in the guest to copy those files
into a runner results directory. With diagnostic export configured, the host
runner collects `local-network/` and `exit/local-network/` under its output
directory, including on failure. For a manual run, collect the printed guest
directory before disposing of the clone.
Run `bash macos/scripts/vm-local-network-setup.sh --self-test` on the host to
check both CLIs with stubs, early completion evidence, and timeout reporting
and failure export.

The host runner `vm-u16matrix.sh` in `~/.local/share/ararat-dev/design/`
uses `~/ararat-vm-share` for transfer. Give each run a unique ID. The runner
extracts results into the requested host output directory. Its `EXIT` trap
removes `<unit>.stage-<run>.tar`, `<unit>.res-<run>.tar`, and the temporary
`.scratch/ararat-bundle.*` bundle, including when transfer or extraction fails.
Archives can remain in the share if the runner stops before the trap runs.
After collecting results, run `macos/scripts/vm-unit.sh stop <unit>` to stop
and delete the clone and remove its `<unit>.` files from the share. Use the
same command after a failed clone, start, or run. The lease occupies the test
slot until `stop` removes it after cleanup. Guest staging and temporary files
stay on the guest disk.

The gate keeps one record per verified executable UUID in the guest user's
`~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/`, on the same
guest disk as `nehelper`'s UUID cache; recreating the guest from a clean image
discards both.

Each record contains the UUID on its first line and the evidence on
its second line. A manual recovery record has a third line, `Source: /absolute/guest/path`,
optionally followed by a space and a parenthesized note. Keep the archived
evidence log at that readable file path for as long as the recovery record is used.

To run the gate manually as `lume` in the guest, use
`bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app`.

If you change Ararat's Local Network decision in the guest, clear the gate
records with `rm -rf ~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate`
so the next check requires fresh evidence. To allow Ararat to reach the LAN
again, turn its switch on. To return to the unanswered state, remove the app
entry in Local Network settings.
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

If a check stalls before the first window, read `ararat-trace: launch` in
`.err`．Times are Unix seconds on the guest．Compare the kernel's `process`
time (when available) with `main`，then check the gaps around framework
loading and the optional database version probe (`store-probe-*`)．The
watchdog starts before `ararat-main`．Chromium calls `prepare-profiles`
before `engine-started`．An existing store opens during profile preparation，
a new one after `engine-started`．`first-window` means the window factory
returned a host，even for a hidden check．`other_windows` excludes Ararat's
own windows，so use the trace to determine whether the host existed．

In `.out`，`last_launch_stage` is frozen at `watchdog_fired_at`．Compare
`watchdog_fired_at - watchdog_started_at` with `watchdog_seconds` to spot
late delivery or a guest clock change．After firing，`window_query_ms`
measures the foreground app and window queries，`timeout_screen_ms` the
capture wait (normally capped at 2 seconds)．`main_queue_responded` says
whether the main queue answered within 500 ms after capture．

For TASK-305，the old 130-second file interval alone cannot locate the extra
70 seconds．Check guest launch and signature logs for a gap before `main`
or during `dlopen`，and database access for a long version probe．A wait
for a previous process before launch is outside the process trace．The
settings-about check uses the mock keychain and skips Safe Storage startup．

On a browser check timeout, inspect `frontmost_bundle_id` and `other_windows`
in the `.out` JSON, even if the check was waiting for something other than a
key window. Little Window and Profile Delete also record these fields on their
own terminal timeouts. Profile Delete samples them before taking a screenshot.
When Little Window continues after a timeout, look under `details` in the
corresponding `<step>_timeout`, `external_after_click`, or `external_after_key` entry.
Each entry in `other_windows` contains the `owner` and `layer` of an
on-screen window from another process, in front-to-back order. The list
excludes desktop elements and windows without a known PID. Unavailable values
are `null`. An empty array means the query succeeded and no windows qualified.
Only UserNotificationCenter entries include `title` (or `null` if unavailable).

If a screenshot fails, search the check's `.err` for `ararat-trace: capture`.
Each failed attempt logs its name and reason once. For example,
`ararat-trace: capture name=settings-appearance-appearance failure=exit(1)`
means that `screencapture` exited with status 1.

On the first timeout reported through `CheckWindowWait`, Ararat checks Screen
Recording access without requesting it and captures the guest's entire main
display, including other apps. Copy the PNG from the top-level `timeout_screen`
path before rebooting the guest. Treat it as sensitive. The check reuses this
result across later timeouts, including Little Window steps. The existing
`screenshot` still shows the window. If capture fails, `timeout_screen` is
`null` and `timeout_screen_failure` gives the reason, such as
`permission_denied` or `timeout` (two seconds). If `screencapture` exits
with status 0 but leaves no file, the reason is `missing_file` (`missingFile`
in the trace). An unreadable or invalid PNG gives `invalid_png` (`invalidPNG`).

For a `c2-close-split` timeout in phase 60, check whether `shown_space_id` is
`default` and whether `selected_item`, `active_item_id`, and
`expected_default_item_id` agree.
The same check applies to `c2-close-selection-registered` and
`c2-close-selection-resolved`. The window can stay in the background.
If only `selected_item` is empty, check the first switch out of Default.
Leaving before the workspace records the selection can save an empty
selection that the window restores on return.

If `quit-empty-other-profile` times out in phase 3, check
`selection_diagnostics.tabs` for both items in `expected_dialog_items`
and for `close-split-a` and `close-split-b`. The check waits for all four
before retrying Quit. In older results with `after_stay.tabs` equal to 3,
compare `close-split-b` in `rows_before` and `rows_after`. On both c1 and
c2, a change from `Open` to `Unloaded` with the same `lifecycle_changed_at`
suggests the second quit cancelled a pending open.

For checks that report a key-window timeout, `window_focus_at_failure` gives the foreign
foreground window and its owner if macOS provides them. If Ararat is in
front, it reports whether Ararat has a key window. `post_event_access`
records whether macOS permits HID event posting. Checks record it before
posting HID events, and key-window timeouts also report it when the check
has yet to post an event.

### Full VM gate criteria

A full VM gate requires `0 missing` and a pass for every applicable check.

The wheel checks report a **presentation-layer approximation** of the spring.
They corroborate the intended refresh cadence with the window's
`CADisplayLink` timestamps and sample Core Animation presentation offsets.
If the main run loop misses the first slot, a second display link on a
separate thread supplies up to two earlier samples from the same screen.
The first read must fall within the first period, with the existing 0.5 ms
clock tolerance. The trace records these samples in `onset_probe` with
`slot` and `read` in seconds from spring start and offsets relative to the page origin.
The trace sets `probe_missed_early_slot` when the first probe read missed its target.
Probe samples count only when `submit_outermost` is true. The check reads the
private `CATransaction.currentState` immediately after commit, the one check-only
private read allowed by the private API rule in architecture.md section 7. An enclosing
transaction (false) or unknown state (null) leaves a missing main onset
inconclusive. Even an outermost commit does not prove the frame reached the screen.

For W4 +catx with `--ararat-trace-space-scroll`, design starts
`/usr/bin/log stream --signpost --style ndjson --predicate 'subsystem == "Ararat"'`
before launch and saves the output per case. Match the two `SpaceWheel` events
(`space-reply-matched` and `main-queue-after-submit`) by process and switch number.
Use the signpost-only run (`+log`) for timing and the verdict. Sampling can pause
the process and change the interval being measured. In a separate run (`+sig`),
start `/usr/bin/sample "$pid" 8 1 -mayDie -file "$O/$n.stacks.txt"` on the Ararat
process when the browser check starts. Use aggregate main-thread stacks as context only.
They cannot identify which function ran at a particular timestamp. In stderr,
`start + marks[].t` gives host seconds. `space-reply-end` marks the end of the
snapshot callback after completion, and `replay-end` ends each replay block.
Use `before-timers`, `before-sources`, `before-waiting-start`,
`before-waiting-end` and `after-waiting` to locate the gap.
When wheel-motion sampling is enabled, the observers at orders 1999999 and
2000001 run at both `before-waiting` and `exit`. Their orders bracket the
host's observed Core Animation observer order.
A change in `transaction_open` from true to false bounds transaction closure.
The order can vary by OS. Missing marks, unknown state or an open transaction
leave submission timing unresolved. These observations never affect the gate.

With `--ararat-trace-space-scroll`, each `SpaceWheelWork` signpost reports one
completed main-thread call as `operation start=… end=…` in host seconds.
Match the process and intersect these intervals with `start + marks[].t` from
`before-timers` to `before-sources` and from `space-reply-end` to the next
`exit-1999999`. Include calls that began before the switch. Count nested
time once. Subtract the union of contained intervals from each parent, even
when names repeat. Leave uncovered time unattributed. Elapsed time includes waits.

Split the first gap at `before-timers-end`. The two `beforeTimers` observers
use orders `Int.min` and `Int.max`. Compare the time between them with the
time from the second to `before-sources`. These marks establish neither the
order among observers with equal order nor which timer or framework ran.
Check for nested loops and missing marks before assigning time.

Compare `replay`, `check-tick`, `check-timer` and `display-link` with
`prepare`, `prebuild`, `attach` and `preview-layout`. Follow `show-space` through
`show`, `sidebar-update` and `snapshot-update`. `snapshot-deferred` measures
enqueueing and `snapshot-drain` measures applying queued updates. Check
`sidebar-rows`, `sidebar-render`, `sidebar-layout`, `container-layout` and
`refresh-look` separately. `settings-model` covers synchronous SwiftUI model
updates only. Keep `drawn_report_only` independent of the presentation verdict.
Compare `check-timer` and `display-link` event counts with `samples[].source`
per switch. Resolve discrepancies before relying on the breakdown.

On both paths, if the spring curve predicts at most half a pixel of motion
at read time, the check needs the next consecutive slot to decide onset.
Only measured positions count.
Jump limits use the spring's expected displacement over each observed
interval, allowing one refresh period of timing uncertainty at each endpoint.
At onset, an observed slot that exactly matches the presentation value
sampled before the spring transaction was submitted is treated as pre-start
only if it differs from the spring's starting position by more than half a pixel.
The check assumes this slot still shows the old frame. A one-slot flash of
the destination space at rest would produce the same sample. The check accepts
this ambiguity because content, geometry, and the spring share a single
Core Animation commit (`0ec11afd`).
At most one onset slot can use that value. The next slot must be observed
and show movement. The pre-start observation is excluded from the jump and
monotone-approach checks. A missing required slot makes the outcome inconclusive
when no other condition fails. Repeat an inconclusive check once per case per
full gate. A second inconclusive result counts as a failure.

In the W4 VM runs at `20547c77` (`+log`), onset was inconclusive for 4 of
12 switches on macOS 27.2.1 and 1 of 12 on 26.4. For the four switches
inconclusive on 27.2.1, the interval from `space-reply-end` to
`main-queue-after-submit` was about 19–22 ms. The same cases and switch positions
on 26.4 took about 4–8 ms. On 27.2.1, the first 18–21 ms of each interval passed
before the next trace mark. The Ararat calls recorded by `SpaceWheelWork`
accounted for less than 0.12 ms of that gap in each case, counting overlapping
calls once. The cause of the gap remains unknown.
We ran each case once per OS. These observations cannot establish whether
the gap caused the inconclusive results.

The wheel trace reports `first_moving_slot_ms`, the time from spring start to
the first refresh slot that satisfies the onset movement check. The value is
`null` when that check does not pass. The timing is report-only.

The check reports suspected hitches as `report_only_conditions.no_hitch`.
The candidate flagged 2 of 68 switches and develop flagged 0 of 60.
In each flagged switch, two consecutive callbacks 126–153 ms into the spring
showed about 0.35 pt of movement against at least 6 pt expected, followed by
a larger step. These samples measure the presentation layer. Open a
follow-up unit if `no_hitch` is false in more than 1 of 10 full-gate runs
of either wheel case.

ScreenCaptureKit is an optional report-only diagnostic. Pass
`--ararat-wheel-skip-drawn-capture` to omit it from timing runs.

For an animated space switch, the sidebar waits for a change in the presentation
offset. A later display link callback must reach the moving frame's target
timestamp before Ararat requests the current window title. Completion or
interruption also releases a pending request, even without callbacks.
Reduce Motion and direct space selection update the title immediately.
In the wheel trace, compare `title-deferred` and `title-refresh` in `marks`.
The latter records `display-link` or `stopped`. Neither proves physical display.

After replay, check `window_title` in the result separately from motion.
For an empty space (`empty` is true), compare `native` (the host's
`NSWindow.title`) with `space`. Check the WindowServer name (`server`) and
the Window menu entries targeting that window (`menu`) against `native`.
A missing name or menu is `null`. An empty array means no matching items.
Inspect Mission Control separately in the guest.

Simulated Touch ID (`screen-passwords-touch-id`) requires the dev-check
engine. For a release engine, report this case as `engine-inapplicable`
and exclude it from the failure count.

Test VMs run on lume 0.10 or later. `vm-unit.sh` starts every clone with
`--audio-device null-output`: the guest keeps a sound device and apps play
to it, but nothing reaches the host. With lume's default host-bridged sound
device, Chromium's audio service in the guest stalled in
`OutputController::RecreateStream_Open` for over a minute, so audible media
never advanced and the audible PiP and media card checks timed out. With
`null-output` the longest `RecreateStream_Open` was 74 ms (2026-12-11).
Do not install BlackHole or change the guest's default output.

## Sync setup after relaunch

Run the bundled executable in the guest console.

```sh
"$HOME/Ararat.app/Contents/MacOS/Ararat" --ararat-check=relaunch-sync
```

The driver creates a temporary profile and workspace, quits, and reopens
the same database. The second launch opens **Settings › Sync** through
search and checks the **Set up sync** heading. The **Create a sync group**
button must be enabled and have a nonempty frame. The check leaves it
unpressed. Expect exit status 0 and a JSON result with
`check` set to `relaunch-sync` and `setup`, `create`, and `ok` all true.

## Menu commands in a window with no tabs

Use a fresh profile and workspace in the VM. With an empty regular window
in front, run **File > New Window**, **File > New Incognito Window**, ⌘N,
and ⇧⌘N. Close each new window before trying the next command. Each command
should open a separate window of the requested type in the source profile.
The source window should stay open and empty.

Repeat after closing the last tab in a regular window. Compare with the base
build in three other states: a regular window with a selected tab, no windows,
and only a private window. The four commands should behave as on the base build
in each of those three states.

Start each of these commands in an empty regular window. Without clicking
the sidebar, verify that the new row is selected and the page is visible.

- **Downloads** shows **Download History**.
- **Extensions** shows the extensions page.
- **Delete Browsing Data…** shows the dialog in Settings. Cancel it without
  deleting any data.

Repeat with a selected tab and compare the results with the base build.
In an empty window, also verify that **Open File…** and **Name Window…**
show their dialogs and **Task Manager** opens its own window.

For the automated check, stage `engine/ararat/test_extensions/empty` at
`$HOME/fixtures/test_extensions/empty`. Launch with a fresh scratch profile and
database, `--use-mock-keychain`, `--ararat-check=empty`, and
`--load-extension="$HOME/fixtures/test_extensions/empty"`. Expect `ok: true`
and `new_windows_from_empty_browser: true` in the JSON result.
Phase 21 checks that a regular Browser and a private Browser attach to
separate child windows in the source profile. Check visibility manually
because `AraratBrowserWindow::Show` skips widget display under `--ararat-check`.
Phase 24 checks each page URL, the selected row, the active tab, and page
presentation. On timeout, inspect `pending_menu_page`. If the row exists but
has no selection, trace `active` in the Chrome insertion transaction through
`stripSnapshot` and `record_active`. If the row is selected but the page stays
blank, inspect `updatePageVisibility` and `checkPagePresentation`.

## Private window startup

Run `--ararat-check=private-window` and `--ararat-screen=private-window` separately
in the guest console. Use `--use-mock-keychain` and fresh temporary paths for
`--user-data-dir` and `--ararat-db` on each run. Check that `ok` is true and
`failed_conditions` is empty.

The second private window submits `about:blank?private-sibling` through the
command bar when it becomes key, without waiting for the initial tab.
Check `private_command_on_key`, `private_command_today_once`, and
`private_command_page_selected`. Today must contain the URL exactly once.
The sidebar selection and the visible page must match that row.
If the check stalls, compare `matches=` in the last `second private command page`
trace with `details.command_today_matches`. A value above one means duplicate rows.

Repeat both modes to check the timing. In `details`, compare
`initial_tab_at_submission` just after Return with `initial_tab_at_dispatch`
just after the command bar calls its commit handler. If
`store_ready_at_submission` is false, the command bar can defer dispatch.
An absent dispatch field means the handler has not run.

- `no_tab` means the host exposed no tab. `unassigned` means its only tab
  still lacked an item ID. Both precede adoption in this scenario.
- `adopted` means the tab already had an item ID. `unknown` means the host
  was unavailable or the tab count was ambiguous.
- `second_key_fallback` records whether the check requested key status itself.

A passing check alone does not establish that dispatch preceded adoption.
If the key notification times out, inspect `observer=` and `second_key=` in
the trace. A missing command bar sets `details.submission_error`.

In both modes, check `details.first_key_before_selection=true` and
`details.second_key_before_selection=false` before window 1 selects the sibling row.
If phase 4 times out at `window 1 key`, these fields hold the last observation.
`unknown` means the host was unavailable.
If phase 5 stalls, compare those values with `first_key` and `second_key`
on the `private-window sibling=` trace lines.

After Clear closes the last private window, Chromium opens a link in a new private window.
`private_link_target` checks that the only tab retains the original URL and
the title `ararat-otr-navigation`, and that its Today row is selected.

## Context menu copy

Run `--ararat-check=copy-menu` from the guest console on C1 and C2 with
`--use-mock-keychain` and fresh `--user-data-dir` and `--ararat-db` paths
under the guest temporary directory. Disable clipboard sharing with the host.
The check saves all pasteboard items and restores them on completion, including
a failed check. A process crash prevents restoration.

Expect 33 true entries in `conditions`. In a regular window, Peek, a private
window and Little Window, the check right-clicks each target twice and runs
the enabled Chromium command by ID. Each attempt starts with an empty
pasteboard. Copy Image and Copy Video Frame must produce the red 64 × 32 image
and the blue 200 × 48 frame respectively. Copy Link and Copy Link to Highlight
must produce the fixture URL with `?target` and the selected page URL with
`#:~:text=AraratHighlightSample` respectively. Chromium adds context to selections
shorter than 20 characters even when the selected text is unique.
The regular window also invokes the
password controller’s `OnAutoSignin` with a synthetic form. No toast or
dismiss timer may remain and neither toast histogram may advance.

## Tab dialogs on an HTTP-only site

Run the screen check from the guest console with a fresh profile for each
compositor. Use the dev app built with the matching engine.

```sh
run=$(mktemp -d "${TMPDIR%/}/ararat-dialogs.XXXXXX")
"$HOME/Ararat.app/Contents/MacOS/Ararat" --ararat-screen=dialogs \
  --use-mock-keychain --user-data-dir="$run/profile" \
  --ararat-db="$run/workspace.sqlite" --disable-features=SystemNotifications
```

Repeat with `--ararat-compositor=c2`. Require `ok`, `conditions.http_back`
and `conditions.http_continue` to be true. The check maps
`ararat-http.example.com` to loopback, skips proxies and designates the
fixture's ephemeral HTTP port as the default for Chromium's upgrade check.
The server answers a TLS handshake with a plain HTTP error. The check waits
for a visible warning attached to the page's window and horizontally centered
over the page. It clicks **Go back**, verifies the permissions page, visits
the same URL again, clicks **Continue to site** and verifies the HTTP page
title. Continuing first would exempt the host on the second visit.

To reproduce on an older engine, serve a page with a link to
`http://a.ararat-http.example.com/` on a plain HTTP listener at
`127.0.0.1:8765`. Return a plain HTTP error immediately for a TLS ClientHello.
Use a new scratch profile and database, the mock keychain and these switches
without a check or screen mode.

```sh
--no-proxy-server '--host-resolver-rules=MAP *.ararat-http.example.com 127.0.0.1:8765'
```

Open the link from `http://127.0.0.1:8765/`. Leave the destination port
implicit so the resolver routes both 80 and 443 to the listener. Use a new
subdomain after each **Continue**. Repeat in a private window, a Little
Window, a Shift-click Peek and each pane of a split. Switch Space and profile
while the warning is open, move the tab to a second window, then close the
first. The warning must follow only the displayed page, including a visible
unfocused pane. Closing the owner must leave no dialog or blocked input.

On a FedCM test page, exercise the passive account picker and the
user-initiated modal. Check the top right of the page in left-to-right
layout and the page center, respectively, after resizing and changing panes.
Moving the tab dismisses the FedCM picker. Chromium keeps the HTTP warning
across the same move.

## Link Peek

Run `--ararat-screen=peek` from the guest console with a fresh scratch
`--user-data-dir` and `--ararat-db`, `--use-mock-keychain`, and the setup above.
Use `--host-resolver-rules="MAP meet.google.com ~NOTFOUND"` to keep the meeting
case offline. It checks the foreground tab's requested URL. The two HTTP
fixture sites are `127.0.0.1` and `localhost`. The check uses a scratch
download directory in the Chromium profile.

Run once on C1 and once with `--ararat-compositor=c2` for the shared compositor's
single-pane path. The screen checks cover the `_blank`, Shift+`_blank`, Enter,
meeting, context-menu, ordinary-tab, modifier, and disabled-switch routes.
The check also exercises redirects, scripted clicks and popups, a download,
`window.close()`, Peek in browser fullscreen, and Little Window Shift-click. The first Shift-click waits for the preview's
load to complete and verifies that its input receives a mouse-down before
typing. It checks the same live page and strip identity after promotion, then
verifies another mouse-down in the promoted tab. The check also covers promotion
during a pending load, rollback after a source close, form
and scroll retention, source focus, source archive, and normal and private
history. Returning to the source tab must focus the retained Peek before the next click.
It resizes the window with Peek open, verifies that the veil consumes
a click outside the preview, and checks the floating sidebar, command bar,
and Find above Peek. C1 also checks that the veil covers both panes of a split.

`peek_accessibility`, `peek_accessibility_dismissed` and `fullscreen_peek_accessibility`
read the window through `AXUIElement`, as VoiceOver does. With Peek open, its page is the
only page in the tree. Direct calls to `accessibilityChildren()` cannot replace
this read: `isAccessibilityHidden()` called inside an `accessibilityChildren()`
override makes AppKit answer another process with `kAXErrorAttributeUnsupported`,
while direct calls still return every child. C2 leaves the workspace page out
of the tree even without Peek, so the dismissed check compares pages on C1 only.

In fullscreen, C1 checks that the selected pane's ring sits above the page
and below Peek. The ring passes clicks through, so a hit test alone misses
a line across the address and page text. After Escape, the ring must still
outline the source pane.

For a visual check, open Peek in a narrow split. Check the exposed edges
of the ring through the veil and the address and text inside the card.
Switch panes, resize the split, switch tabs and return. Repeat in light
and dark appearances with Increase Contrast both on and off.

Both compositors run the [Peek page request matrix](research/peek.md#requests-from-a-peek-page).
Each case checks that the app responds, the card is present or dismissed as
expected, and the hint is shown only for requests that require it. The fixture
uses fake capture devices for the media request.
Both compositors also check that a source-tab alert appears while Peek is
open, can be answered with Return, and still allows the same Peek to close
with Esc. The result is `source_alert_reachable_during_peek`.

Use `--ararat-screen=peek` for the full Link Peek check and
`--ararat-check=peek` to check only the opening animation.

The `peek` and `all` suites also run `--ararat-check=peek` twice per compositor
with fresh scratch paths and `--use-mock-keychain`. Leave the guest's Reduce
Motion setting off for the normal-motion control. That run must report
`reduce_motion_source: "system"` and `normal_motion_installs_open_animation: true`.
The run with `--ararat-peek-reduce-motion` must report
`reduce_motion_source: "override"` and `reduce_motion_skips_open_animation: true`.
Only the scratch-guarded focused check accepts the override. Both runs open a
real Peek and sample `peek.open` on its attached layer immediately after
`animateOpen` returns. A missing sample or condition fails the check. Each
compositor and motion setting has its own result file.

`focus_waits` records the start and end of each focus wait.
`focus_at_timeout` records the state when a wait times out. The default snapshot reports
`key_window`, the AppKit `first_responder` class, and
`renderer_view_focused` (whether the target tab's native page view or a
descendant is first responder). The input, Enter, `_blank` and same-site fixtures also report
`document_has_focus` and `active_element_is_source` as separate values from
the fixture title. The check waits for the rendered fixture title before
clicking. `mouse_down_target` records the element that last received a
DOM `mousedown`. Missing observations are JSON null. In Peek, a `waitForFocus`
timeout adds the shared `window_focus_at_failure` diagnostic when its target
window is still missing or fails to become key. That timeout also adds
`post_event_access`. The result also reports `post_event_access` after the check
has posted a HID event, whichever step fails.
Print records the actual key window in `print_trace`.

For a failure, start with the milestone in `timeouts`. Each entry includes
`workspace` with the key window number, window visibility, selected items,
tab live IDs and URLs, the presented Peek live ID and URL for each workspace,
and both Peek settings. `request_count` is the end offset in the top-level
`fixture_requests` at that timeout. The list retains earlier timeouts from
overlay and presentation checks even when later cases run.

`mouse_down_traces` records the AppKit hit and receiver for left and right
clicks. `key_traces` records the key, modifiers and responder. `pointer_traces`
records the window and screen point for HID input to the sidebar, source alert
and print preview. Fixture documents install their handlers before publishing
a rendered title. Their event POSTs identify the source URL, event, target,
`isTrusted`, link href and target attribute, modifier keys and user activation.
The server records these POSTs and loopback destination GETs with their Host
headers in arrival order. Native controls use the AppKit or HID trace.

`settings_trace` shows both stored switches and the effective values Chromium
read from its delegate for the selected item. The automatic value also depends
on whether the item is pinned. The disabled-switch cases wait for those reads
before sending input. `route_traces` includes the event and request slice for
each route click. For `off-shift`, compare the trusted Shift-click and GET with
the destination tab in a newly identified workspace window. For the explicit
menu command, `menu_trace` lists the menu items, highlighted item before each
arrow or Return, and the title confirmed with Return. The check also requires
the router to receive the source's explicit context-menu action, the destination
GET and the resulting Peek.

`blank_routes`, `same_site_route`, and `meeting_routes` record the rendered
source and its native click target, the fixture's event POST, the original
and active strip tabs, new tabs or windows, and the Peek URL and first paint.
Local destinations also have a GET. The offline meeting trace checks the
requested URL of the new foreground tab for both plain and Shift-clicks.

`redirect_route` waits for the source fixture's rendered title before clicking.
It records the native click target, the link's trust, href and user activation,
and any GETs for `/peek/redirect` and `/peek/redirected` with their Host headers.
`peek_states` records observed changes in presentation, live ID, visible URL, title and
first paint. The timeout includes these observations, the source and active
tabs, and the source view's presentation state. The check requires the final
URL and first paint in Peek, the original source tab to stay selected at its
original URL, and the same tab count. It can pass when the 302 completes before
the intermediate URL is observed.

`download_route` waits for the source fixture to render and sends one Shift-click.
`fixture_requests` records the DOM click target, `isTrusted`, Shift, href and the
attachment GET. `mouse_down_traces` records the AppKit recipient. The check
releases the held response once the expected Peek URL is visible, its hint is
hidden, and the GET is pending. First paint is observational because the
attachment can replace the initial navigation before it paints. `peek_states`
records the live ID, URL, hint and held request state. After release the check
requires a downloads-list entry, dismissal of the empty card, and the source
tab still selected at its original URL. A timeout waiting for the download
and card dismissal includes the downloads-list URLs and the current Peek's
live ID and URL.

`print_trace` identifies the print preview among the parent window's new
children by a web area with scheme `chrome` and host `print`. Chromium can
discard input after navigation until the first paint, even when the preview
has focus. Before clicking the print heading once via HID, the check waits
for an enabled button in the visible preview and for the preview's input
router to report `active=true`, `blocked=false` and `ignoring=false`.
It checks the router again when the dialog is key and the first responder
is the renderer or one of its descendants. It records the state in
`print_trace.at_escape.input_router` immediately before sending Esc once.
If the router stays inactive until the timeout, the check fails.
The trace records the click target,
the resulting focus, and the renderer accessibility child counts, roles and
URLs for new windows. It also records the parent, dialog and key window
numbers, first responders, preview visibility, modal state, and Peek live IDs
and titles at Esc and on timeout. The check reports modal dismissal,
`afterprint`, retention of the same Peek, and the parent's return to key
status as four independent outcomes. Renderer accessibility remains enabled
for subsequent cases in the process and can affect their timing.

For this Esc only, stderr contains `ararat-trace: peek-print-escape` lines
immediately before and after the synchronous `NSApp.sendEvent` call.
Compare `kind=keyDown code=53`, the target and key window numbers, and each
first responder's class and membership in the selected renderer's view tree.
`observed_print_host=true` refers to the earlier scheme and host check.
The trace makes no further accessibility queries. A Chromium filter log
between the lines establishes log order only. It cannot identify the key
Chromium filtered or map a window to a FrameSinkId.

`popup_traces` records the ordinary-tab and Peek `window.open` checks.
Both wait for the fixture to render after installing its click handler.
The fixture title reports the `button#trigger` click, `isTrusted`,
`navigator.userActivation.isActive` at handler entry, and whether
`window.open` returned null or a WindowProxy, threw, or is still pending.
The trace includes any fixture `GET /peek/popup` requests and the URLs and
titles of new tabs and popups. Both checks require a WindowProxy return and
a popup with its opener. If the wait times out with no new popup after a
trusted `button#trigger` click with user activation, the result reports
`BLOCKED`.

`resize_trace` records the requested window frame, the geometry and native hit
before and after resizing, and the DOM elements that received both probe clicks.
`mouse_down_traces` records the expected and actual AppKit recipients for the
source input, route, fullscreen and resize clicks, alongside the key window
and fullscreen transition state. The fullscreen checks wait for the window's
completion notifications before sending clicks in the new state.
The pending-load promotion check clicks the Open as Tab button again while
promotion is pending and requires one live tab and one persisted Today row
for the destination.

On C1, `inactive_pinned_split_click` reports whether the first cross-site
link click in an inactive pane of a pinned split opens Peek or navigates that
pane. This observation is informational.

## Space creation before typing

Run `screen-space-name+png` in the VM exit suite on macOS 27 and 26.4
with the guest argument `--ararat-screen=space-name`.
The check keeps the same form open until all four captures finish.
It then types `Research` and submits the form.

1. Read `details.create_page_samples` in the last line of `screen-space-name+png.out`.
   The first tick that sees the open form captures `create-page`.
   Later ticks capture `create-page-100ms`, `create-page-500ms`, and `create-page-2000ms`
   at or after each offset from the return of `showCreateSpace`.
   Use `start_s` and `end_s` for the actual monotonic interval in seconds.
   It includes writing the view tree after the screenshot.
   `reentrant_ticks` counts ticks ignored during that capture.
2. For each successful sample, match `image` to the entry in `images`.
   Compare the PNG with its matching JSON. Look for **Create a Space**,
   an empty **Name** field, and no Dock. Check that `CreateSpaceView.hidden`
   is false and `SpaceDockView.hidden` is true.
3. Record the first interval that shows the form. If the previous sidebar
   remains visible after two seconds, report a possible product issue with
   both files and the timings, even if the check passed.

## Confirm a Look for all spaces

Run `screen-look+png` on both macOS versions. Inspect
`images.apply-confirmation_popover` for the overwrite warning and both buttons.
The editor keeps its size. Each time the confirmation opens, Cancel must
have keyboard focus and both buttons must have visible, enabled markers
in the key popover window.

The check opens **Use for All Spaces** from the menu three times. Each time,
it reads the marker frames. It clicks the centre of Cancel with CGEvent on
the first pass, sends Escape on the second and clicks **Use for All Spaces**
with CGEvent on the third. Cancel and Escape must leave all saved Looks and
the space journal count unchanged. Confirm must save the source Look once
per space. After each action, both confirmation markers must leave the
window and the Transparency, Grain and menu markers must be enabled again.

For an external accessibility check, read `look_ax_window` and `look_ax_pid`
from the JSON line immediately before each of these stdout phases.

| Phase with `ok=true` | Minimum time before the next action |
|---|---|
| `apply_confirmation_focus` | 5 seconds before clicking Cancel |
| `apply_editor_restored` | 3 seconds before reopening the menu after Cancel |

The interval starts at the first report. Losing and regaining focus does
not restart it. Check that both phases, `apply_escape_input`,
`apply_escape_no_write` and the other conditions pass. On timeout, compare
`menu_selection`, `probe.cancel_frame`, `probe.apply_frame`,
`probe.cancel_has_focus` and `probe.editor_restored` with `images.timeout_popover`.
The in-process accessibility tree can be empty. The check records
`ax_snapshots` and accessibility focus for diagnosis only.

Use `screen-look+png+ax` for an external check. The runner starts the reader
only if `accessibility` and `daemon_running` are both true in the Cua Driver
status. If the reader does not run, the app check can still pass. Treat
external accessibility as unverified in that case.

In 9zzzf Cua Driver returned `ax_window_unresolved` for the popover’s
window ID (`look_ax_window`). The parent window exposes the popover as an `AXPopover`.
At each phase use `list_windows` to identify the single visible 800 × 600
parent window with the same PID alongside the popover. Pass the parent ID
to `get_window_state` in the same session.

In 9zzzg (`ee8e3c93`), macOS 27.2.1 (parent 133) and 26.4 (parent 118)
gave the following results. The IDs apply only to this run.

- `look-ax-confirm.txt` showed the warning heading and text, and Cancel and
  Use for All Spaces as `AXButton` elements supporting `press`. The whole
  parent tree contained 17 `AXButton` entries.
- After Cancel, `look-ax-editor.txt` showed Look options, Transparency and
  Grain. The whole tree contained 33 `AXButton` entries.

Both JSON responses reported `elements_complete=false`, so an omitted
element cannot be assumed absent. Actual accessibility focus and VoiceOver
speech remain unverified.

## Local Network permission after it is answered

After staging the bundle at `~/ararat-app/Ararat.app`, run this as `lume` in the guest:

```sh
bash vm-run-in-console.sh 150 /bin/bash vm-local-network-prompt.sh ~/ararat-app/Ararat.app
```

The base already holds a Don't Allow decision for this path. The check registers the
network helper with LaunchServices so that macOS checks its DNS traffic, then opens and
quits Ararat 12 times in a row. It fails if macOS asks for the permission again, or if a
launch hard-links the main executable, because macOS can then see the app at a path that
has no saved decision. Exit 3 means that macOS blocked no connection, so the check could
not tell.

## Settings screenshot after reversing the space wheel

Run `screen-settings-spaces+png` in the VM exit suite on macOS 26.4 and 27.
The guest runs `--ararat-screen=settings-spaces`. In the case's `.err` file,
check that phase 11 logs `reversed wheel landed` and then
`flushed settings drawing`. Phase 12 must log `capture spaces` on the next
tick with the Spaces pane visible and Reversed still selected.

In the last JSON record of `screen-settings-spaces+png.out`, check that
`ok` and the conditions `scroll_wheel_natural`, `scroll_write_reopen`,
`scroll_wheel_reversed` and `capture` are true. Match `images.spaces` to
the exported `*settings-spaces-spaces*.png` and inspect the Reversed setting.
The shared prompt screenshot check reads the saved PNG once. It rejects
unreadable or incomplete images and any image with no pixel at alpha 255.
An image without an alpha channel counts as opaque.

## Cross-profile dock refusal

Run `screen-dock+png` in the VM exit suite on macOS 27 and 26.4.
For the first drag, the check presses 6 pt above the row's bottom edge and
aims 3 pt below the top of the target cell to leave the dot visible.
The second drag and the non-screen check still use the centers.

In `screen-dock+png.out`, inspect `details.refused` for the sample taken
immediately before capture. Both the synthetic drag `point` (x, y) and the
target `frame` (x, y, width, height) use sidebar points measured right and
down from the top left. Check that `target` is `named`, `state` is `dot`,
and `inside`, `refused` and `not_allowed` are true. The measured `alpha`
must differ from 0.35 by less than 0.001. The top-level cell and cursor
fields describe the end of the run.

Check that `capture_refused`, `refused`, `escape`, `drop_duration` and
`drop_refused` are true under `conditions`. Compare the last dot in
`images.refused` with the same dot in `images.cells`. Record whether the
copy leaves it visible and whether it looks dimmer. The window capture
omits the cursor. The sample cannot establish the badge's appearance,
and `drop_duration` checks the configured duration only.

## Save Page in an extension popup

Run `vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID '^page-only-extension-popup$' matrix`.
Phase 61 waits for the regular probe tab's JSON title to report
`hash="#popup"` and `popupResult.type="popup"` with no error.
It records the baseline at `before` once every regular tab has navigated, finished loading and
matches its stored URL and nonempty title. The check then navigates the popup.

In phase 62, the popup must be key and its page must finish loading.
When focus moves, `probe.js` updates the regular probe tab's JSON title.
Only that item's `kind.Tab.saved_title` may change between `before` and
`before-save`. Any other change fails the check before ⌘S.
Once every regular tab matches its stored metadata again, the check records
a new baseline and sends ⌘S. Verify `page_only_save`, `app_popup` and `rows_unchanged` are true
in `page-only-extension-popup.out`.

In `page-only-extension-popup.err`, look for `ararat-trace: page-only-extension-popup`.
At `wait-baseline`, check `report_ready` and the regular tabs' `stored_matches_live` flags.
Each `before-save` trace shows the diff from `before`, including while the check
waits for metadata. Phases 63 and 64 compare `after` and `after-cancel` with
the last successful `before-save`. Both compare the full title and ignore
only `window` and `last_selected` rows, which still appear in `diff`.
`read=false` means the snapshot was unavailable. A failed comparison also records `popup_key`,
`active` and `frontmost_bundle_id`.

## Site controls after Allow

Run `--ararat-check=site-controls` five times on macOS 27 with a fresh profile
each time. Keep each run's `exit/site-controls.err` and result separately.
The screen variant `--ararat-screen=site-controls` emits the same trace.
Find `ararat-trace: site-controls phase=` on stderr. Compare phase 10
(`popover=chooseBegin` through `popover=chooseEnd` with `accepted=true` for Allow)
with phase 11 (Reset, `item=-1`). The popover should stay open between choices.
`popover=show` follows presentation. If the wait says `reset choice` with
`popover=false` and no `chooseBegin item=-1`, the visibility guard stopped
Reset. The check calls the action directly without tracking a menu.

`popover=performClose` marks an explicit request from Ararat.
`popoverShouldClose` allows closure. `popoverWillClose` marks its start and
`popoverDidClose` its completion. A forced close can skip the question.
`reason=nil` means no reason was supplied. A standard reason does not identify
the trigger. Compare `keyWindow` and `eventWindow` with `hostWindow` and
`popoverWindow` while shown. A detached view may report `popoverWindow=nil`.
Check `front` (bundle ID) and compare `t` with `eventTime` in seconds since boot.
`event` is the last AppKit event's raw type (1 for leftMouseDown, 10 for keyDown).
The event may be stale or absent. Its timing alone cannot establish cause.

## Two extension actions below the URL field

Run `screen-ext-actions+png@windows,urlfield-one,urlfield-two` in the VM exit
suite. The guest uses `--ararat-screen=ext-actions` and
`--load-extension=$X/windows,$X/urlfield-one,$X/urlfield-two` with
`X=$HOME/fixtures/test_extensions` and a fresh profile.

Check `conditions.capture_grid_popup` in `screen-ext-actions+png.out`.
`details.grid-popup` gives the popup and capture rectangles in screen points
(`popup_pt`, `capture_pt`). Both `contained` and `painted` must be true.
The check samples the teal and purple halves at two heights in the PNG.
Use `images.grid-popup` to identify the final capture and verify that
“Ararat extension popup” is legible. In `images.site-controls-grid`, check
that the connection label ends in an ellipsis and leaves 8 pt before
“All Site Settings…”. The site controls check verifies the gap in `internal_footer`.

In `screen-ext-actions+png.out`, verify that `conditions.capture_two_overflow`
and `details.two-overflow.visible` are true. Match the UUID in
`images.two-overflow` to the collected `ext-actions-two-overflow` PNG and
JSON. At a sidebar width of 199 pt, check that both buttons appear below
the URL field. Compare the view tree with `details.two-overflow`. The
`row_pt` and each tile's `frame_pt` use sidebar coordinates in points.
Each entry in `tiles` pairs the extension ID with its frame. Both tiles
should be 32 pt high, match `expected_tile_width_pt`, and sit 8 pt apart
(1 pt tolerance for width and gap). Check `images.three-actions` separately
for three buttons inside the field at 240 pt.

## History banner during and after a retry

On macOS 27 and 26.4, run
`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID . exit 'screen-toasts+png'`.
The guest uses `--ararat-screen=toasts`. The check simulates History purge
failures and holds both completion callbacks after **Try Again**.

1. Compare `toasts-banner-retrying` with `toasts-banner` in the PNGs and
   matching JSON files. Before the retry capture, the check verifies that
   both purges are pending and both windows for the profile show the warning.
   The PNG shows the original window. Its banner keeps **Try Again**.
2. Check that the banner disappears in `toasts-retry-success`. The check
   returns success for both requests and waits for an empty queue and
   hidden banners in both windows before capture.
3. In `screen-toasts+png.out`, verify that `failed_conditions` is empty and
   `conditions` reports `capture_banner_retrying`, `retry_clears`, and
   `capture_retry_success` as true.

## Downloads row spacing and status in the Library

Run `screen-downloads+png` in the VM exit suite. The guest runs
`--ararat-screen=downloads`. After phase 14 returns to Default, the check
captures the completed downloads in the Library and closes it before opening
the private window.

In `screen-downloads+png.out`, check that `conditions.capture_library_multirow`
is true. Open the PNG named by `images.library-multirow` and look for
`complete-check.txt` and `resume-check.bin`. The earlier `images.library`
shows the running download.

`page_row_deltas_pt` lists the vertical distances in points between consecutive
visible row origins, in table order. Two rows yield one value. Record the
values without applying a threshold.

After the multirow capture, phase 141 measures the synthetic status
`1,023.9/1,024 MB, 23 hours left` for the completed `resume-check.bin` row.
The buttons still belong to the completed download. The check changes only
the status label for the extra capture and restores it immediately.
This sample makes no claim about the text Chromium generates.

Read `synthetic_status` in the same output. Compare `text_width_pt` (the
full string in the label font, excluding cell padding) with `field_width_pt`
(the actual label width). If the text fits, the check skips the extra PNG
and reports `unverified_fits`.

Only inspect `images["library-status-synthetic"]` when `overflows` is true
and `synthetic_status.phase` is `awaiting_visual_check`. Look for an ellipsis
between the visible beginning and end of the status on one line, clear of
the buttons. If the image is missing or ambiguous, or the phase differs,
leave truncation unverified. The existing pass criteria do not cover it.

## Download quarantine

In the guest console, set `app` to the test bundle's executable path.
Use a fresh directory for each run.

```sh
run=$(mktemp -d "$TMPDIR/ararat-downloads.XXXXXX") || exit 1
"$app" --ararat-check=private-downloads --use-mock-keychain \
  --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite"
```

The loopback server serves a text file and a ZIP containing only `readme.txt`
to both regular and private windows. The check reads the saved files without
opening the archive. Require `ok: true` and an empty `failed_conditions`.
Under `conditions`, all four keys ending in `_quarantine` must be true.
Each requires a nonempty `com.apple.quarantine` attribute.
For a failed attribute lookup, `quarantine_errno` gives the system error number.
The archive names are `regular-check.zip` and `private-check.zip`.
The check excludes disk images and executable files.

All four conditions ending in `_where_froms` must also be true.
Check `where_froms` for details about `com.apple.metadata:kMDItemWhereFroms`.
For `regular_txt` and `regular_zip`, require `status: present` and `source_matches: true`.
The first entry in `urls` must match the requested URL. The second entry, if present, is the referrer.
For `private_txt` and `private_zip`, require `status: absent` (`ENOATTR` only).
A missing observation, `read_error`, or `invalid_plist` fails the check.

## Profile deletion

Apply the profile deletion runner patch to the design scripts. Run
`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID . profiledelete`
against the disposable VM to run only this check. The full gate includes
it through `full-exit-extras.txt`.

On every `profiledelete` launch, including each `verify` restart, pass
`--disable-features=SystemNotifications,AsyncDns` as a single argument.
The fixture rejects separate switches and any other feature list.

`--ararat-check=profiledelete` uses a fresh `ararat-profiledelete.*`
temporary directory for each case. It creates three fixture profiles,
including a workspace registration with no Chromium directory. The live
case verifies the Settings refusals, duplicate names and confirmation,
beforeunload refusal, download hold and cancellation, and window closure.
It verifies that the deleted profiles stay unregistered after search, external routing,
Arc data-only import, and restart. The `archive_preserved` result checks the
original IDs and URLs of both seeded Archive entries in the surviving profile's
Archive. It reads the surviving profile's
fixture cookie, password, and extension, and checks the saved download.
The mixed-window fixture waits for the target page's loopback GET and
matches its live tab ID in the regular Default browser. The live case
clicks the download link and checks the page's trusted click and the
download request. It enters the search in the command bar, delivers the
external URL through Launch Services, and waits for the Arc import report
after clicking Not Now.

Five more launches stop with SIGKILL after the intent is saved, after
Chromium windows and history writes have drained, after Chromium
unregisters the target (before its directory is gone when possible), right after the directory is removed but before Local State records it, and after the workspace commits deletion. The runner
requires the expected checkpoint and signal status before relaunching
the same fixture. It checks the resulting workspace, `archive_preserved`,
Chromium registry, and directory cleanup after every relaunch.

The runner keeps the output and trace for each launch under `exit/`.
On a check failure or step timeout, the result records the case, step,
and `snapshot.markers` for the Settings controls and attached sheet.
Each marker has a frame, effective enabled state and optional text.
A missing marker is `null`. The runner saves the case's screenshot and
view tree alongside the output when capture succeeds.
The trace records the mouse hit or key responder and names each wait
condition as it is met. The snapshot includes loopback requests, browser and
tab IDs, the last input, and the command bar and import states.

## Password details and unsaved changes

Run `screen-settings-passwords+png` with the development check bundle and synthetic entries.
In `screen-settings-passwords+png.out`, `conditions.detail` confirms that the revealed fixture
matches the expected value and the `passwords-revealed` marker is present. The check masks
the field before taking the detail screenshot. The `settings-passwords-detail` capture must
contain `passwords-hidden` and no visible `passwords-revealed` marker.

Check `discard_prompt`, `keep_editing` and `filtered_back` under `conditions`. Back asks
before discarding a draft. Keep Editing preserves it and Discard restores the filtered list.
The check uses simulated authentication.

## Air Traffic destination menus

Run `screen-settings-air-traffic+png` in the VM exit suite with a fresh database.
The guest runs `--ararat-screen=settings-air-traffic`. Allow event posting and
screen recording. Keep Settings unobstructed during capture.

In `screen-settings-air-traffic+png.out`, use the following `images` keys to
inspect the PNGs in order. Each filename contains `ararat-prompts-settings-air-traffic-`
followed by the key and a UUID.

1. `settings-air-traffic` shows Routes before adding `example.com`.
2. `settings-air-traffic-row-menu` shows the open destination menu on the new `example.com` row.
3. `settings-air-traffic-default-before-press` shows the saved row after its menu closes.
4. `settings-air-traffic-default-menu` shows the open menu on Default destination.

Check that both open menus show Most Recent Space before the check selects it.
The check waits 0.2 seconds during menu tracking before each capture. Verify that
`conditions.capture`, `row_destination`, `default_stored`, `default_routes` and
`command_bar_ime` are true and `failed_conditions` is empty. A successful capture
alone does not verify which menu is visible.

## Traffic lights when a popup opens

Run `screen-window-drag+png` with both compositors. Check that
`conditions.private_draw_frames` and `conditions.popup_draw_frames` are true.
Under `details`, each of these keys groups window coordinates by stage.
`opening` starts when the host installs the bar, before the window appears.
Each `viewWillDraw` sample starts with the close, minimize and zoom button
rectangles followed by the bar rectangle. The buttons must be visible and
centered vertically in the bar, with centers 19.5, 42.5 and 65.5 pt from
its left edge. The tolerance is 0.5 pt on each axis. A missing opening
sample or a single misplaced button fails the check even if it recovers.
The probe stays active through the subsequent drag (`drag`).

From `initial` (page loaded) through `title`, `push`, `back`, `forward` and
`reload`, all recorded rectangles must match the first loaded sample.
The former `private_lights` poll ran after reload. Laying out the content
subtree leaves the separate title bar outside its scope, so that reading
alone cannot establish what AppKit drew.

## Little Window site and destination

Use a disposable VM with a local HTTP server on port 8080. Serve a test
page with a login form and a submit button. Use dummy credentials only.
Map the following host to loopback in the guest.

```text
trusted.com.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.example.co.uk
```

1. Give the default Space a name that starts with **Research** and continues
   for at least 80 characters. Open the test page in a Little Window.
   Resize from 800 to 640 to 480 pt. Repeat with a long profile name.
   Check that the address ends in **.example.co.uk**. The ellipsis belongs
   at the start. Compare the host with Peek and a private popup. All three
   omit the port. Press Command-L to check the complete URL.
2. Hover over **Open in** and focus it with VoiceOver. Both must give the
   full destination. The button must show the start of **Research** even
   when the rest is truncated. Choose another default Space in Settings
   and verify the label, tooltip, and spoken name change together.
3. Submit the login form. Dismiss the save prompt without declining it.
   While the password button is present, check both labels again. Use
   the button to reopen the prompt. Repeat the resize with the offer gone.
4. From a click handler on the test page, call
   `window.open(location.href, "_blank", "popup,width=240,height=320")`.
   Resize through 320 and 400 pt. Check that the address and password
   button stay clear of the history, profile, and destination buttons.
   Tab through the visible controls in both directions.
5. Repeat with a host made of 63 lowercase w characters followed by
   `.test`. At 480 pt the full host should wrap above the controls.
   Widen the window until the address fits on one line. The bar should
   return to 48 pt. Compare `127.0.0.1`, `[::1]`, `例え.テスト`, and
   `مثال.إختبار` with Peek, including on error pages.

The bar reserves the width of the registrable domain, the preceding dot
and ellipsis when needed, and enough of the Space name to identify the
destination. Chromium supplies the domain for the visible URL, including
private registries. The bar measures the full host when the suffix cannot
be matched, so an IP address or a single label stays intact.

As space runs out, the shortcut hint goes first, then the end of the Space
name. The profile collapses to its dot because its menu still identifies
it. Copy Link and Extensions yield next, then the margins and address
symbol. The password offer stays available because it reopens a pending
prompt. The bar separates the address and controls into two rows before
either label loses its reserved space. Page requests below 240 pt use a
240 pt window to fit the controls. If the domain alone exceeds the address
row, the bar grows into the page area to show the whole host.

## Peek keyboard navigation

Use a disposable VM and both compositors. Serve the [Little Window test page](#little-window-keyboard-navigation)
and a link to it. Shift-click the link to open Peek. With Keyboard navigation
off, compare Tab, Shift-Tab and Space with the previous build. Expect the
same behavior. Turn on **System Settings > Keyboard > Keyboard navigation**.

1. Type `a b` in First. Tab visits Inner 1, Inner 2 and Trap. Tab and
   Shift-Tab in Trap change its value to Handled and keep focus there.
2. Click Last. Press Tab three times. Expect a ring on Open as Tab, then
   Close Peek, then a caret in First. Reverse with Shift-Tab back to Last.
   Check that only one ring appears and that neither disabled arrow gets it.
3. For a separate history check, add `<a href="#one">One</a><a href="#two">Two</a>`
   to the page. Reopen Peek and click One, then Two. Hold Space briefly
   on Back. Expect one history step to `#one`. Tab through Back, Forward,
   Open as Tab and Close Peek. Press Space on Forward and expect `#two`.
   Skip hidden or disabled buttons.
4. Hold Space on Close Peek. Only Peek closes. Reopen it and hold Space on
   Open as Tab. Expect one new tab. Repeat with Escape and ⌘O respectively.
5. Keep a Peek in each of two source tabs. Switch tabs while the bar has
   focus, then press Tab. Repeat immediately after closing Peek, in a narrow
   split and in browser fullscreen. Focus must stay in the visible page or
   its bar. Check that the pane border stays below Peek.
6. In Accessibility Inspector, inspect Open as Tab by pointing at it, then
   expand the Peek group from the window root. Compare both results with
   the button list before and after Tab reaches the button. Expect
   `AXButton` named Open as Tab, identifier `peek-open-as-tab`, and
   `AXPress`. Record the role, title, description, identifier, focused state
   and parent chain for it and `peek-close`. If the list omits it, save the
   unfiltered tree and the list query. Check whether the query uses only
   the description, whether the title holds the name, and which ancestor
   first omits the child. Capture the focused AX element at any stop
   without a ring. A successful mouse click alone does not pass this check.

## Little Window keyboard navigation

Use a disposable VM. Serve this HTML and a second page containing only
`<p>Empty</p>` over loopback. Use the same profile and window size on the
TASK-160 build and the candidate. Record the focus order with Keyboard
navigation off in both builds. Also compare the main window with the
setting on. These sequences should match across builds.

```html
<input value="First">
<iframe srcdoc="<input value='Inner 1'><input value='Inner 2'>"></iframe>
<input value="Trap" onkeydown="if(event.key==='Tab'){event.preventDefault();this.value='Handled'}">
<input value="Last">
```

Turn on **System Settings > Keyboard > Keyboard navigation**. Open the first
page in a new Little Window. Use physical Tab and Shift-Tab presses.

1. Click Last and press Tab. The focus ring moves to Profile when both
   history buttons are disabled. Continue through Address, Copy Link,
   Extensions, Open in, and Choose a space. The next Tab puts the caret
   in First. Type a character to verify that the page receives input.
2. From First, press Shift-Tab. Expect Choose a space, the other buttons
   in reverse order, then Last. Reverse direction halfway through the bar
   and check that each press moves one stop.
3. Navigate to the second page. Back now precedes Profile. With no page
   controls, leaving the bar focuses the page. The next press reenters
   the bar at the corresponding end. Repeat backwards. Go back and check
   that Forward replaces Back. Resize a page-created narrow popup and
   verify that hidden controls never receive the ring.
4. From First, Tab visits Inner 1, Inner 2, then Trap. From Trap, either
   direction changes its value to Handled and keeps the caret there.
   Click Inner 2 and verify Shift-Tab visits Inner 1 and First before
   entering the bar.
5. Click First and type `a b`. Check that the field contains the space
   and no bar action runs. Repeat with Keyboard navigation off, then
   turn it back on.
6. From Last, Tab to **Copy Link**. Hold Space briefly, then release it.
   Expect one copy notification. Paste into First and check the URL.
   From First, press Shift-Tab to focus **Choose a space**. Press Space
   once. The space menu opens and stays open. Press Escape to close it.
7. Repeat step 3 of [Little Window site and destination](#little-window-site-and-destination)
   with dummy credentials. Dismiss the prompt and use Tab and Shift-Tab
   to reach **Save Password…**. Compare its ring with **Copy Link**.
   Check the ring again at 240, 320, and 400 pt. Press Space once.
   The save prompt reopens once.

Blink sends `TakeFocus` after it exhausts the page. The native bar selects
each responder explicitly because AppKit key view order alone failed in
the Clear Archive VM check. The main window still passes traversal to
Chromium Views, which has no Tab route to the AppKit sidebar.

## Little Window profile switching

In `screen-little-window@windows`, `profile_switch` checks that one Little Window
remains in Profile 1 at the original URL and the origin stays in Default.
The Swift tests in `LittleWindowNavigationTests.swift` control the retry clock.
They check that the profile button stays disabled during a switch, duplicate
selections have no effect, and closing the original cancels the retry.
A refusal or a 10-second timeout keeps the page, shows “Couldn’t switch profiles”
in the original window and enables another attempt. The tests also open an
external URL during a successful retry and check which window receives it.

## Little Window stacking

Run `screen-little-window+png@windows` in a disposable VM with TextEdit closed
and event posting enabled. The check opens a temporary document in TextEdit
before each external URL. With no input, expect the new key window above
TextEdit and the previous Little Window below it (`external_window_key`,
`external_window_order`).

For the third and fourth URLs, the check simulates another external URL
being processed so the incoming URL stays queued. The existing Little
Window receives a click on the third request and a Right Arrow key press
on the fourth. While Ararat is active, each input must invalidate the same
window order restoration candidate that was valid before the input
(`click_cancelled_restore`, `key_cancelled_restore`). If the check brings
the existing window forward before input, it sets `before_click_forced`
or `before_key_forced` to `true` in `details`.

For `external_after_click` and `external_after_key`, phase 32 starts a separate
two-second interval on the first tick when URL processing has finished,
the queue is empty and the new window is the key window. On that tick or a later tick
within the interval, Ararat must be active, the new window must be key and
the front-to-back order must be new window, existing window, TextEdit.
Losing key status leaves the monotonic clock running. A late match fails.
The check moves the fourth window only after the verdict.

In `screen-little-window+png.out`, inspect both entries under `details`.
Compare `first` with the entry's final `front_to_back`, `text_edit_index`,
`active`, `key` and `uptime`. Check `elapsed` and `timed_out`. A pass also
records `matched_uptime`. All times are in seconds.

The check then brings TextEdit forward, clicks the exposed Little Window
to activate it
(`click_activation`), and invokes New Little Window (`in_app_window_order`).
Both windows must stay above TextEdit, with the new one in front, within the
same two-second interval as above. Inspect `details` for the window numbers in
front-to-back order. Check that TextEdit exits and the temporary
`little-window-*.txt` file is gone after the run.

## Fullscreen window buttons

Run `--ararat-check=fullscreen` and `--ararat-screen=fullscreen` separately in
the guest console with fresh profiles and databases. The first check simulates
fullscreen. The screen check uses AppKit and requires an unlocked display.

In the screen result, check `close`, `minimize`, and `zoom` in each record.
All three must be present and have `alphaValue` equal to 1.

| Record | Expected state of all three AppKit buttons |
| --- | --- |
| `lights_normal` | Hidden before entering fullscreen |
| `lights_escape` | Hidden after Esc exits page fullscreen |
| `lights_resized`, `lights_restored` | Hidden after the width changes and after the original frame returns |
| `lights_browser` | Visible in browser fullscreen with the sidebar buttons hidden |
| `lights_shortcut` | Hidden after ⌃⌘F exits browser fullscreen |
| `lights_green`, `lights_docked` | Hidden after the green button exits page fullscreen and when the sidebar is docked |

On timeout, look under `completed`. Compare `width` before and after the
`setFrame` call. This check does not drag the window edge.

## Today menu and Favorite favicon

Run the screen check with a fresh test profile. The guest argument is
`--ararat-screen=sidebar-rows`.

```sh
vm-u16matrix.sh "$PWD" "$BUNDLE_DIR" "$OUT" "$BUILD_ID" . exit 'screen-sidebar-rows+png'
```

In `exit/screen-sidebar-rows+png.out`, require `ok=true` and an empty
`failed_conditions`. For each path under `images`, find the PNG whose name
ends with the path's basename.

1. Compare all eight items in `tab-menu` with `details.today_menu.titles`.
   Check the margin below **Archive Tabs Below** and compare its enabled state
   with `details.today_menu.below_enabled`. The check aligns the last item with today-b for capture.
   It does not test the position of a right-click menu.
2. Compare the four entries below under `details` with their matching images.
   Require the same `id`, `parent` and `saved_url` throughout. The ID must differ
   from `details.source`. The check duplicates the Today tab at
   `http://localhost:<port>/switcher/red?favicon` into Favorites.
   Earlier pages use `127.0.0.1` so host fallback cannot reuse their icons.
3. In `favorite_saved`, check for a yellow tile icon, `unloaded=true`,
   `selected=false` and empty `live` and `owner`. In `favorite_live`, check
   that the loaded, selected tile still shows the yellow icon.
   The last three entries must share the same nonempty live ID and window owner.
4. In `favorite_unread`, the background tab has loaded a data page titled
   **Changed**. Check that the yellow icon disappears and the unread dot appears.
   In `favorite_read`, reselection clears the dot. The icon stays absent.

This check covers one session. It cannot distinguish an exact URL lookup
from fallback on the fixture host or prove persistence after restart.
The Favorite steps use no audio or mute commands.

## Tab focus

`screen-keyboard` checks that the successor tab's renderer gains focus after
closing the active tab. The check waits for focus before requesting fullscreen.
`screen-split-focus` checks that typing reaches the newly selected pane after a
sidebar selection and after closing a command panel that stayed key during the switch.

In `split-focus` and `screen-split-focus`, require `sidebar_leaves_split`.
The check opens Home1, Home2 and Left in order, resizes the window to 1200 × 800,
chooses **Tabs → Add Split View** and opens Right in the new pane. It presses
Home2 in the sidebar and releases the mouse after activation completes. One click
must show the Home2 page and remove the divider and focus ring.
The earlier `single_after_split` check calls `workspace.select` directly, so it
skips the interval when the sidebar holds page updates for a possible drag.

For the interactive check, open two pages with autofocus inputs. Switch tabs
and type without clicking the page. Return to the first tab and verify that
typing resumes in its input. Repeat in a private window. In Little Window,
open a page with an autofocus input and verify that it accepts typing on arrival.

Switch the selected tab while the Find bar owns the keyboard and verify that
typing still edits the Find query. Repeat with the command bar and with the
sidebar URL button's Edit URL mode. While each editor is open, keep it open
across the switch and verify that the next keystroke reaches that editor.
Dismiss the panel and verify that subsequent typing reaches the selected page.

## Clear Archive keyboard navigation

Use a disposable VM profile with enough archived tabs for the confirmation list
to scroll. In **System Settings → Keyboard**, turn **Keyboard navigation** on
before launching Ararat. Open **Library → Archive → Clear Archive…** and check
that the list starts at the top and **Cancel** has focus.

- Press Tab nine times. Focus cycles through **Clear Archive**, the list,
  and **Cancel** three times. From **Cancel**, press Shift-Tab nine times.
  Focus cycles through the list, **Clear Archive**, and **Cancel** three times.
- Cancel the sheet. Turn **Keyboard navigation** off, relaunch Ararat, and
  reopen the sheet. Press Tab six times and Shift-Tab six times. Each direction
  cycles through the list and **Cancel** three times.
- In both modes, check that the list shows its focus ring on entry and clears it
  on exit. Scroll the list partway down and repeat the cycles. Check that its
  scroll position stays fixed when focus enters and leaves. Cancel the sheet.

If a stop is missing, inspect the local key monitor in `beginArchiveDeleteSheet`.
On macOS 27, assigning three `nextKeyView` links after `beginSheetModal` still
left focus on the list after Tab and skipped it on Shift-Tab from **Cancel**.
Calling `keyDown` directly with a test responder bypasses application dispatch.

1. Check that the monitor receives key code 48 and that `event.window` is the
   sheet. If the monitor never runs, trace the key through the host application's
   `sendEvent` before it reaches AppKit.
2. Check `NSApp.isFullKeyboardAccessEnabled` at the key press. With navigation
   on, expect `true`. Compare the sheet's `firstResponder` with the three stops.
3. Compare the target with `firstResponder` immediately after
   `makeFirstResponder` and again on the next run loop turn. If focus changes
   twice, trace the second call. If the list moves, check whether
   `adjustScroll` runs after `enteringByTab` resets.

## Restore permission bubble capture

Run `keyboard-screen-default` or the `screen-keyboard-mainscope` extra to reproduce phase 232.
Use `screen-keyboard-mainscope+png` to export the PNG and view tree with the logs.
Read `restore_bubble_capture` in the corresponding `.out` file.

`state` holds the sampled bubble frame, host frame, anchor coordinates, layout
direction, and visibility. After observing `visible=true`, the check parses
the bubble frame and records its `width` and `height`. It evaluates
`width_ok`, `height_ok`, `anchor_ok`, `window_matched`, and `screenshot_ok`
in that order. Each field is `true` if the check passed, `false` if it failed,
or `null` if an earlier check prevented it from running. The window must be
visible and have exactly the sampled frame. The capture must produce a readable
PNG with an opaque pixel and save the view tree.

The check tracks the first matching `window_number`. Two consecutive ticks
must report the same frame and `alpha=1`. The check allows two seconds after
opening the bubble to start a capture, including one retry on a later tick
only for `no_opaque_pixel`. It never reopens the bubble.

Read `stage` and `elapsed_ms` for the latest sample. Each entry in `attempts`
records the capture result and elapsed time since opening. An empty array
means no capture ran. If `screenshot_ok` is null, check for `timeout` or
`window_changed` as well as failed geometry checks.

When `screenshot_ok=false`, `screenshot_failure` identifies the failed
step in that attempt. `setup` means the check could not prepare the capture. `launch` means
`screencapture` could not start. For `exit`, read `screenshot_exit_status`.
`missing_file` means `screencapture` exited with status 0 but left no file.
`invalid_png` means the file exists but could not be read, validated, or decoded.
`no_opaque_pixel` means decoding succeeded but no pixel had alpha 255.
`json_write` means saving the view tree failed.

On capture success, all five fields are `true` and `screenshot` matches
`restore_screenshot`. On `error="restore bubble capture"`, find the first
`false` in that order. If visibility times out, `visible=false` records the
last sample and all five fields are `null`. Check the `.err` trace for the
phase reached when `restore_bubble_capture` is absent.

## Reopening Find

`screen-keyboard` closes Find on an ordinary tab and reopens it with the
same query. The old result must clear on close. The fixture must return
three matches again before navigation.

Ordinary tabs and Peek both use Chromium's `FindBarController::Show`.
With a prefilled query and no selected text, Chromium can count matches
without selecting one. Check that the count stays blank until the final
reply. Expect `3 matches` with no selection and `1 of 3` when Return
selects the first match. A final zero count displays `Not found`.

`FindBarTests.swift` checks the element, notification name and payload
sent to the accessibility API. It also checks that repeated results stay
silent. This test does not verify that VoiceOver speaks them.

To see what VoiceOver says, read its caption panel in a disposable clone:

1. Run `defaults write com.apple.VoiceOverTraining doNotShowSplashScreen -bool true`,
   then `open -a /System/Library/CoreServices/VoiceOver.app`. Wait until the
   panel at the bottom left says that VoiceOver is on.
2. Start the Cua Driver daemon and session, and hide its cursor with
   `cua-driver call set_agent_cursor_enabled '{"session":"u","enabled":false}'`.
3. Type in TextEdit first. The panel must show each letter. If it does not,
   the Find results below mean nothing.
4. Open a page with 12 matches. Press ⌘F, then ⌘A to replace the shared
   query, and type one letter at a time with `press_key` and
   `"delivery_mode":"foreground"`. Capture the desktop with
   `get_desktop_state` about three times a second, because the panel shows
   only the latest text.
5. Expect `1 of 12` after typing, a new position after Return, ⇧Return and
   the Next button, and `Not found` for a query without matches.

## Optional Find spinner observation

Run `vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID '' exit 'screen-find-pending+png'`
separately from the keyboard gates. The guest uses `--ararat-screen=keyboard
--ararat-find-pending-check` without the main or space matrix flags. The check starts
with an empty field and zero matches. It searches once for `ararat-pending`
on the local `/find-large` page, which contains 200,000 occurrences.
Only for this fixture, matching text and a positive count in the original tab
and profile identify the current result. Request IDs are diagnostic only.
The bar reports `-1` before a request or after a reset. The first request can use `0`.

In `screen-find-pending+png.out`, check for `case` equal to `find-pending`.
`find_pending_request_before` is the Find bar's request ID immediately before
the search. Compare `find_pending_first` and `find_pending_last` for the first
and last polls. Each records `elapsed_ms` since the request, the Find bar's
request ID (`request`), whether the field equals `ararat-pending` (`text_matched`),
the bar's `raw_final` flag, match count (`matches`) and `spinner_visible` in the host window.
`find_pending_elapsed_ms` equals the last poll's `elapsed_ms` and includes polling and capture time.

Read the following times in milliseconds from the same request. The check omits
each key if it never observed the corresponding state.

| Key | First observation |
| --- | --- |
| `find_pending_first_new_request_ms` | The ID exceeded `find_pending_request_before`, regardless of field text. |
| `find_pending_first_current_ms` | The field matched and the count was positive in the original tab and profile. |
| `find_pending_first_spinner_ms` | The spinner was visible, regardless of ID or field text. |

`find_pending_final` becomes true when the current result has `raw_final=true`,
even if the ID stayed the same. If it is false at the first poll at or after
15 seconds, check the tab, profile, field text, count, and final flag.
The timeout alone cannot establish search duration.

After 0.25 seconds, the check attempts a capture once if the current result
is pending and the spinner is visible. `find_pending_capture_attempted` includes
failed saves. The check sets `find_pending_captured` to true only if the save
succeeds and both polls around capture meet all conditions. In the original tab
and profile, the field must match, `matches` must be positive, `raw_final`
must be false, and the spinner must be visible. Inspect `find-pending_screenshot`
for the spinner and a blank count. A false flag, including a fast search, leaves
the spinner unverified and does not fail the run. Exit 0 alone does not confirm capture.

## Saved favicon in an unloaded split

Run the VM exit suite with `vm-u16matrix.sh "$PWD" "$BUNDLE_DIR" "$OUT" "$BUILD_ID" . exit 'screen-split-commands+png'`.
The guest runs `--ararat-screen=split-commands`. After the three-pane check,
it opens `/switcher/red?favicon` on 127.0.0.1, waits for the yellow favicon,
and uses Add Split View to open `/search` on localhost on the right.
It duplicates the split with `duplicateItem` and leaves the copy unselected.

In `screen-split-commands+png.out`, require `ok` and all four conditions
`unloaded_split`, `saved_favicon`, `no_favicon` and `capture_unloaded-favicon`.
Under `unloaded_favicon`, `ids` lists the copy and its left and right panes.
All three IDs must appear in `unloaded`, `live` must be empty and `icons`
must contain only the left pane ID. Open the PNG in the exit results whose
name ends with the basename of `images.unloaded-favicon`. On the unselected
row immediately below the original, verify a yellow icon on the left and
a globe on the right.

## Safe Storage startup

With the candidate app staged in the disposable VM, run this in
the unlocked GUI session. Use the executable inside the candidate bundle.

```sh
bash macos/scripts/check-safe-storage.sh ~/ararat-app/Ararat.app/Contents/MacOS/Ararat --alert
```

The check writes a persistent cookie and a saved password with the mock
Keychain. It verifies that both SQLite rows contain ciphertext, launches the
same scratch profile with a simulated cancellation, and expects exit 44 and
identical ciphertext. If the denied launch reaches profile startup, it reads
both stores before reporting failure, so the comparison can detect a deleted
cookie row. A final launch reads back and compares both values.
The check prints only the results of those comparisons.

With `--alert`, one more simulated cancellation shows the production alert.
Press **Retry** and confirm the alert returns after a fresh startup attempt.
Press **Esc** to activate **Quit** and confirm a clean exit without a browser
window. The mock denies every attempt in this run. Omit `--alert` for the
unattended check.

## Preview notification branding

Run `uv run --script macos/scripts/check-bundle-branding.py <Ararat.app> <Chromium out/Ararat>` on the built bundle. This checks display names, icon bytes, localized usage descriptions, and the branded resource IDs in the English and Japanese locale packs.

For the first-launch check, use a clean GUI account or an ad-hoc-signed scratch copy with fresh bundle IDs in the disposable VM. Register the copy with LaunchServices before launching so Notification Center can resolve the app name and icon. Use separate scratch profile and workspace paths and pass `--use-mock-keychain`. Leave `SystemNotifications` enabled. Capture `usernoted` with `log stream --level info --predicate 'process == "usernoted"'`, then run `bash macos/scripts/check-notification-permission-log.sh <log> <test app bundle ID>`. Capture the single banner with the Ararat name and icon, then dismiss it without granting permission.

## Sidebar media player

When switching between the seed and fixture tabs, the check waits for a new, applied selection command identifying the destination tab. Chromium can report the new active tab before the workspace processes that command. The check verifies window focus separately before sending input to the fixture.

In the guest, copy `macos/Tests/AraratUITests/Fixtures/media-session.html` and the directory `macos/scripts/pip-fixture` side by side into the scratch directory. For the video-only negative case set `ARARAT_MEDIA_VARIANT=video-only`; the full check also needs guest audio for the audible video PiP and audio card cases. Pass the HTML file’s absolute guest path as `--ararat-media-fixture=/tmp/.../media-session.html`. Run `--ararat-screen=mediaplayer` in the guest console with the usual temporary `--user-data-dir`, `--ararat-db` and `--use-mock-keychain`. Grant the signed test app Accessibility and Screen Recording access for both variants. The video-only run also opens manual PiP from the page and returns to the opener. The full run checks that another page can replace the card’s Document PiP only after the pending request completes.

The check starts playback with HID clicks, compares the card with the fixture's playback and track counters, and checks the space dock's frame before and after presenting the card. It also exercises a silent source, two same-title sources, dismissal, and returning to a split in another space. Playing and paused sources must survive tab mute and unmute with the same generation and playback order. Stream end while muted, reload, renderer crash and close must invalidate stale commands. A same-document URL change must retain the session. The result contains the passed conditions and the paths of window captures and their accompanying view trees.

The screen check also starts element-muted playback in the foreground, then switches tabs and verifies that Chromium pauses it and that the card stays hidden. It uses Tab to focus Pause and Space to pause the source. Before launch, run `defaults write -g AppleKeyboardUIMode -int 2` as the guest user so that buttons take keyboard focus. AppKit reads this value from the user's global domain, so the `-AppleKeyboardUIMode` launch argument has no effect. Without it the check fails before sending Tab.

Check these cases separately in the VM:

- **R1** Start playback in a background tab. Also start playback with the tab already muted and verify that it produces no card.
- **R3** Verify isolation across windows, profiles, and normal and private windows. Verify the Little Window hand-over.
- **R4** Verify truncation of a long title and the fallback icon for a missing favicon.
- **R5** Dismiss the card with ×, then start playback again in the same source and verify that the card reappears.

The 56 pt card height, 6 pt gap above the dock and immediate presentation are Ararat's initial design choices. Arc measurements are pending. The manual PiP check requires an eligible video, two changing frames in the same overlay window, a retained card, rejection of repeat and competing requests, and a re-enabled button after exit.

## Page translation

Disconnect the guest's network adapter and run
`macos/scripts/check-translation-screen.sh /path/to/Ararat.app/Contents/MacOS/Ararat`
from its logged-in GUI session. The guest serves its own HTTP fixture over loopback.
The fixture contains an iframe in the page's language. Its text must stay
untranslated, because Ararat translates only the main frame.

Translation uses Apple's on-device framework, so there is no server address to
replace. A clone has no language data and tests the menu, the page changes and
**Show Original** with the fixture translator. To see the failure path, open a
page outside the check and choose **Translate to …**. macOS shows
**Download Languages to Translate**. **Done** must leave the original text and
offer the same translation again.

When the check starts from a shell, macOS 27.2.1 can ask to let `bash` or
`sshd-session` record the screen. Leave the prompt unanswered. It can take the
key window and time out the check, so run this check last in the clone.
The JSON result names the installed Apple language pair or the fixture translator,
lists the screenshots, and reports whether the private URL marker appeared in
the scratch Chromium profile or workspace database.

## Quit shortcuts and confirmation

In the unlocked guest console, set `app` to the regular test bundle's executable.
Run one flag per fresh clone on macOS 27.2.1 and 26.4. Use a fresh temporary
profile and database. The new binding stays in that database.
Keep the browser in front. Use the US keyboard layout for the synthetic key events.

```sh
flag=--ararat-quit-confirm-check
run=$(mktemp -d "$TMPDIR/ararat-quit.XXXXXX") || exit 1
"$app" --ararat-screen=quit "$flag" --use-mock-keychain \
  --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite"
```

Require exit 0, `ok: true`, no failed conditions and three successful confirmation
panels. With the default ⌘Q, require `closing_after_offset` to equal
`[true,true,false,true,true]`. For the other two cases, check `quit_binding`,
`quit_steps` and `conditions.quit_binding`. The check reloads the saved shortcut
and verifies the Quit menu item. ⌘Q must leave the browser open and must never
confirm a panel.

Check all three attempts in `quit_dispatches`, including the cancelled panel.
Chromium briefly sets the Quit item's action to `cr_executeDummyCommand:` to
flash the menu. Expect `flash, didSend, deferred` for this shortcut path.
For a real `terminate:` action, expect `terminate` followed by one `didSend`
and one `deferred` in either order. After Stay, the check restores the key
window and updates the menu before retrying. On timeout, inspect `quit_state`.

Read `quit_paths` in acceptance order, excluding the cancelled panel. Check
each entry against the same process's lifecycle log. A Quit menu dispatch
(`menu`) should have one `appkit_terminate origin=menu` immediately before
the corresponding deferred confirmation. A shortcut handled by Chromium
(`chromium`) should have none. The shortcut can take a different path on retry.
Require exactly two `true` values for `chromium`, one for `menu` and one `false`
between attempts for Stay. For example, `["chromium","menu"]` requires
`[true,true,false,true]` in `closing_after_offset`. With no binding, both
entries must be `menu` and the sequence must be `[true,false,true]`.

- `--ararat-quit-confirm-check=rebound` opens the panel with ⇧⌘K.
  Look for `oldKey, repeatKey, shortcut, accepted` after the panel opens.
- `--ararat-quit-confirm-check=unbound` opens the panel through the Quit menu item.
  Look for `oldKey, enter, accepted` after the panel opens.

Both cases cancel with Escape first, choose Stay at the page's beforeunload
prompt after confirmation, then retry and leave. The checks use the shortcut
recorder and synthetic key-down events. The browser receives one old ⌘Q before
the first attempt. The check does not count renderer deliveries or send key-up
events. Physical input, Cmd+Q after a failed or cancelled
Sparkle install, logout and restart still need manual checks.

### Quit from an empty Space in another profile

Run the command above with `flag=--ararat-quit-confirm-check=empty-profile`.
The check opens two windows with tabs in Default, then switches the front
window to Work in Profile 1. It waits for that profile's Browser to exist
with no active tab. Sending ⌘Q earlier would miss the empty Browser's command
handling. Cancel must leave both windows open with Work still in front.
The next ⌘Q must show confirmation again and accepting it must quit Ararat.
Require exit 0, `ok=true` and `quit_confirmation_panels=[true,true]`.

### Quit with a debugging port

Run `bash vm-run-in-console.sh 150 /bin/bash vm-debug-port-quit.sh /path/to/Ararat.app`
in the guest. The script repeats the default confirmation check with
`--remote-debugging-port=9333`. Ararat must stay open after Cancel and after Stay
at the page's beforeunload prompt, then exit after the last Quit. Require
`true` and exit 0. A process left behind reports `timeout: true` and
`will_shut_down: false` in `stdout` under the printed directory. Such a process
ignores a later launch and stops macOS from restarting.
On macOS 26.4, the first run after a clone boots sometimes times out before the
beforeunload prompt appears, with or without the port. `failed_conditions` then
includes `dialog_seen`. Run the script once more in the same clone and keep
both results. A second failure fails the check.

## Update states in Settings → About

Run `screen-settings-about+png` in the VM exit suite on macOS 27 and 26.4
with a development build without an attached updater. The guest argument is
`--ararat-screen=settings-about`. In `screen-settings-about+png.out`, check
`ok=true`, `failed_conditions=[]`, `conditions.rows=true` and `conditions.capture=true`.
Row presence and capture success cannot distinguish update states. Compare
all ten PNGs in `images` with the table.

| Image key | Title and detail | Button or progress |
| --- | --- | --- |
| `about` | Updates are unavailable | — |
| `about-notChecked` | No recent update check | Check for Updates |
| `about-checking` | Checking for updates… | spinner |
| `about-upToDate` | Ararat is up to date · Checked … | Check for Updates |
| `about-available` | Ararat 1.2 is available | Check for Updates |
| `about-downloading` | Downloading Ararat 1.2… | 45% progress bar |
| `about-downloading-unknown` | Downloading Ararat 1.2… | indeterminate bar |
| `about-ready` | Ararat 1.2 is ready · Restarting brings your windows back | Restart to Update |
| `about-failed` | Couldn’t check for updates · The Internet connection appears to be offline. | Try Again |
| `about-noCompatibleUpdate` | No compatible update · Requires a newer version of macOS. | Check for Updates |

Check that “Check for updates automatically” is disabled in `about` and enabled
and on in the other nine images. After the first capture the check substitutes
mock updaters and restores the original updater on completion or capture failure.
Leave the controls untouched. This check does not exercise Sparkle transitions,
update checks, downloads, installation or restart.

## Sparkle Preview update and relaunch

Build the fixture on the host from the repository root. The script signs both
Preview builds ad hoc and uses a disposable Ed25519 key under `.scratch`.
It removes the private key on exit. Transfer only the printed guest directory.

```sh
set -e
guest=$(direnv exec . env -u SDKROOT DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  CPATH=/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/clang/21/include \
  macos/scripts/build-vm-update.sh "$HOME/chromium-build/src/out/Ararat/Chromium.app")
```

With `ARARAT_VM_STORAGE` set, run the following on the host for each guest OS.
Use a fresh clone for each mode. Keep the ZIP files free of quarantine attributes.
The guest needs only the system tools and Ruby.

```sh
mode=valid
unit=sparkle-$mode
macos/scripts/vm-unit.sh start "$unit"
share=$(mktemp -d "$HOME/ararat-vm-share/sparkle.XXXXXX")
ditto "$guest" "$share"
lume ssh --storage "$ARARAT_VM_STORAGE" --timeout 750 "ararat-$unit" \
  "ditto '/Volumes/My Shared Files/ararat-vm-share/${share##*/}' ~/sparkle-guest &&
   cd ~/sparkle-guest && bash vm-run-in-console.sh 700 /usr/bin/env ARARAT_TEST_VM=ararat-$unit /bin/bash vm-update-test.sh $mode"
```

The guest serves `http://localhost:8765/appcast.xml` and the ZIP on
`127.0.0.1` only. Count the completed HTTP requests in `http.log`.
The runner starts build 1000 once. Sparkle must relaunch build 1001 at the
same path with a different PID. Both builds use the same temporary profile,
database and mock keychain. The check requires startup and clean exit records
and verifies the installed bundle with `codesign --verify --deep --strict`.

Collect the printed guest directory's logs before running
`macos/scripts/vm-unit.sh stop "$unit"`. Repeat the second block with
`mode=invalid`. Sparkle must reject the altered feed signature before requesting
the ZIP. Build 1000 must remain installed.

For `stay` and `leave`, exit 3 means **inconclusive**. Build 1000 timed out
recovering at `active` or `frontmost` with UserNotificationCenter in front.
The runner must also time out, with a matching `timed-out` marker and
both the server and build 1000 still running. A `failed` marker takes
precedence even if the deadline has passed.
Keep the nonzero status. Collect `alert-before.log`, `alert-launch.log`,
`alert-blocked.log` and `blocked.log` alongside the run logs.
The observer reads window metadata and uses Accessibility only if already
trusted. Only the exact English Preview Local Network question from the same
foreground PID identifies that prompt. If `ax=false` and the window title
does not identify the prompt, keep `prompt=unknown` and check the wording
against the guest VNC frame. Collect info-level logs separately with a live
stream started before launch. Those entries can expire before the timeout.

While the dialog is visible, before stopping the clone, set `CUA_VNC_SERVER`
and `CUA_VNC_PASSWORD` from that clone’s `lume ls` entry. Use only its local
VNC endpoint (`127.0.0.1:PORT`). Skip permission setup. From another host
terminal run `cua-driver permissions vnc shot ".scratch/$unit-$(date -u +%Y%m%dT%H%M%SZ).png"`
with the same `unit`. Record the question, explanation and button labels
verbatim with the guest OS, mode and PID. Keep unavailable text unknown.
Do not click, dismiss, grant permissions or retry in that clone.

To test Cmd+Q after cancelling Sparkle's quit request, repeat the second
block with `mode=stay` on a fresh clone. Transfer the same `$guest` directory.
Build 1000 loads `http://127.0.0.1:8765/stay` and arms beforeunload before
requesting the signed 1001 update's restart. The fixture clicks **Stay**,
waits for the same tab and PID to recover, then sends one synthetic Cmd+Q.

On both guest OS versions, collect `events`, `started-1000`, `relaunch`,
`observed`, `timed-out` or `failed`, `http.log`, `browser.log` and `lifecycle.log` from
the printed guest path before stopping the clone. Shutdown can terminate
helpers and add errors to `browser.log`. The probe logs changes in modal
and quit state there for up to 150 seconds. The runner waits up to 160
seconds after the relaunch notice.
After Stay, if Preview is inactive or in the background, the probe asks a
guest helper once to activate the running Preview PID. Before Cmd+Q, it
checks the foreground PID, app activity, key and visible browser window,
quit warning setting and Quit menu shortcut. Check the UTC timestamps,
`gate` and observed values in `browser.log` if recovery stalls.

Leave the guest untouched during the check. The runner collects lifecycle
logs for build 1000's PID even on failure. After `sparkle_vm will-relaunch`,
the first request must log `appkit_terminate origin=other`, then
`quit_confirmation origin=sparkle outcome=bypassed` and
`quit_termination_accepted` exactly once, before the probe sends any input.
Swift records `quit local sparkle` when it sees no quit Apple event and
applies the Sparkle bypass. These records do not identify the sender.

The probe checks the same host, tab and `liveId` throughout the attempt.
It checks that the page needs to fire close events before restart and
after each Stay. That check can return false while the dialog is open.
While Chromium is quitting and closing all windows, the probe looks
for a visible modal window separate from the host, with no quit
confirmation pending. It requires exactly two visible, enabled buttons
in the English guest, **Leave** and **Cancel** (Esc). The probe records both
key equivalents. Leave had Return on 27.2.1 and no equivalent on 26.4. It clicks
**Cancel** and requires `quit_appkit_cancelled` and recovery before Cmd+Q.
If it stalls, check the last `gate`, window numbers and button details
in `browser.log`. The key-window flag is diagnostic only.

The probe watches the same Quit item until the synchronous quit callback
during synthetic Cmd+Q. Chromium can briefly highlight that item by
substituting `cr_executeDummyCommand:`. The probe infers the Chromium
route (`cmd-q chromium flash didSend`) only from that action's start
and completion in order, with no second `appkit_terminate`.
For `cmd-q menu terminate`, the callback must occur inside `terminate:`
and the engine must log `appkit_terminate origin=menu` once.
A repeated `appkit_terminate origin=other`, an unknown action, mixed
routes or missing, repeated or reordered notifications are inconclusive.
The first quit consumes the Sparkle exemption even if the user stays.
Installer retries follow normal confirmation rules until another relaunch notice.

`stay` passes only if Cmd+Q shows the panel while the cycle is pending.
Expect `Observed Cmd+Q confirmation: shown` and the same origin
(`menuKeyboard` or `other`) for deferral and cancellation. The probe cancels
the panel and checks that build 1000 is alive with beforeunload armed.
A second Sparkle bypass records `bypassed` and `failed` immediately.
A cycle end before the panel or incomplete evidence cannot establish a pass.
The output locates `cycle-finished` or reports its absence only from
`will-relaunch` through the last recorded event. The installer may still be running.

For a separate observation, repeat the second block with `mode=leave` on
a fresh clone. Do not relaunch manually. After Stay and Cmd+Q the probe
accepts the panel, checks the same beforeunload dialog and clicks **Leave**.
Require the matching deferred and accepted origin, termination acceptance
and clean exit of the original PID. Collect `exited-1000`, `observation.log`
and any `restart`, `started-1001` and `exited-1001` records with the logs above
instead of expecting `observed`.

The runner waits 60 seconds after detecting exit and reads the installed
`CFBundleVersion` at the original path even if no restart was observed.
The log gives UTC timestamps for the exit marker, observation end and any
new process entry and completed startup. A restart marker records process
entry. A missing startup marker leaves startup unconfirmed. Missing or
inconsistent evidence is reported separately. Neither the installed version
nor a restart determines success. No restart during the window is valid.

## Quit cancellation

Use a disposable VM and two regular windows. Record each host's raw
`checkClosingEvents()` after the starting offset, `checkTryingToQuit()` and
`isClosingAll()`. The table uses T for true and F for false. Use one page
with a beforeunload handler for the exact Stay sequences.

| Entry | Cancel confirmation | Wait for downloads | Accept | Accept then Stay |
| --- | --- | --- | --- | --- |
| AppKit or command bar | empty | empty | T | TF |
| Chromium AttemptUserExit | empty | TF | TT | TTF |
| Chromium AttemptExit | no Swift prompt | TF | TT | TTF |

Swift schedules the confirmation before `AttemptUserExitConfirmed` or before
AppKit continues. Chromium's `AttemptExitInternal` sends the first T and calls
the Mac platform code synchronously. The controller sends the second T only
when it proceeds to close browsers. The platform passes the early notification
to the controller directly. A wait returns NO even when the download profile
has no browser and `g_ararat_reopen` prevents creating one. Only an outstanding
early T needs an F here. A nested broadcast during the prompt supersedes it.
The broadcast carries no request ID, so a concurrent individual close during
a real quit still rolls back on quit cancellation.

1. Run each case separately with the flags in the second column.
   Check `closing_after_offset`
   equals `[true, true, false, true, true]` for Stay then retry in the screen
   checks. Each rejected confirmation must leave the offset unchanged.
   Additional browsers may independently broadcast F during unload reset.

   | Case | Check flags |
   | --- | --- |
   | `quit-cancel` | `--ararat-check=quit-cancel` |
   | `quit-multiple` | `--ararat-check=quit-cancel --ararat-multiple-quit-check` |
   | `close-multiple` | `--ararat-check=profiles --ararat-multiple-close-check` |
   | `quit-split` | `--ararat-check=quit-cancel --ararat-split-close-check` |
   | `screen-quit` | `--ararat-screen=quit` |
   | `screen-quit-confirm` | `--ararat-screen=quit --ararat-quit-confirm-check` |

2. Start a blocking download. Open `chrome://quit` as a new tab from the
   command bar. Confirm the engine logged `origin=engineAttemptExit` before
   treating this as an AttemptExit test. Also probe a Chromium IDC_EXIT
   invocation and identify its actual entry from the confirmation log.
   If the URL or command is unavailable, record that and exercise AttemptExit
   through the engine's AraratQuit entry in a VM fixture.
3. Choose Wait and verify `quit_downloads_cancelled`. Repeat with a download
   from a profile whose last browser has closed, verifying the no-browser
   branch in the debugger. Compare both cases with direct AppKit quit.
   Repeat during the prompt and again after cancelling. A nested Chromium
   request adds no events. A fresh retry gets its own sequence.
4. After each cancellation both flags must be false in each window. Select
   another tab in each, retry Quit from the command bar and cancel. Close
   one window and verify handoff and removal of only that window's record.
   Separately hold B's handoff, cancel A's individual close and release B.
   B must finish closing. If both were closing for quit, Stay must restore both.
5. With a visible eligible extension app window, check for
   `quit_with_apps_close_browsers`. Test Stay and acceptance separately.
   On acceptance record whether the process and any empty host survive,
   then open a window, use it and retry quit after closing the app window.
   Record unavailable entry points as unverified.

### Observe Quit with a visible Chrome App

Run `screen-quit-emptyhost+oslog` on an unlocked disposable VM. Stage
`engine/ararat/test_extensions/keep` at `$HOME/fixtures/test_extensions/keep`.
Use the usual fresh temporary home, nonexistent profile and database, mock
keychain and `--ararat-screen=quit --ararat-empty-host-check
--load-extension="$HOME/fixtures/test_extensions/keep"`. Start OSLog capture
before launch. Keep stdout, stderr and the log even on timeout (105 s).

Run `screen-quit-emptyhost-allempty+oslog` separately with fresh paths.
It adds `--ararat-empty-host-variant=all-empty` once to the same arguments.
It makes A key and waits for both selections to finish before closing
the live tabs of A and B. Before sending ⌘Q it requires one continuous
second with A key, both hosts empty, no pending selection in either host
and zero Browsers across all profiles. Regaining key status can request
a reload, so losing key status or observing a pending selection restarts
the wait. Check `hosts[].pending` in `emptying_state` and `cmd_q`.
The check does not bring A back to the front while waiting. It fails with
`reload_raced` if a live ID outside the initial `discard` set appears
while emptying, even if no sample caught the count at zero. It also fails
with `reload_raced` if a Browser returns after zero and before or at quit
acceptance. Dismissing the confirmation panel can make A key again.
Compare `select-origin`, `select cancel before dispatch` and `open-result`
in stderr. A cancelled request alone does not prove a Browser returned.
Require `browsers=0` at `cmd_q` and `accepted`. The `cmd_q.candidates` array lists
the remaining Today rows. Require C’s `select.item` to be one of those IDs.

For both checks, compare `cmd_q.hosts` with `select.hosts` and
`selection.hosts` in `.out`. Each host lists its window ID, Browser presence,
tabs by live and item ID, selected and active items, key and closing flags.
Match C’s `item`, `liveTab`, `liveWindow` and `storeSelected` against those
tabs to see whether the store still points to a closed window.

For the all-empty check, start with `emptying.hosts`. Each `discard` marks
a request. `emptying_state` records changes observed in the hosts or Browser
count. A new live ID indicates a different tab even if the count stays
constant. Match timestamps, window IDs and command IDs with the
`ararat-trace: empty-host` lines in `.err`. Compare `transaction-selection`
commands with `close-successor open`, `select-origin` and `execute` to
identify what opened the tab. These diagnostics do not affect the verdict.

Keep Ararat active. Both checks send ⌘Q with two regular windows A and B
and “Ararat Keep 158” visible.
Require the same two IDs in `normal` and `keep=true` at `cmd_q` and `accepted`.
Use the app PID and epoch from `accepted`. Require a later
`quit_with_apps_close_browsers` event for that PID in the
`net.iodine2.ararat` lifecycle log. At +3 and +30 s verify the same live
process externally by PID, start time, state and executable, even if the
launcher has exited. Both `sample` rows must have `timely=true`, `keep=true`
and `normal=[]`. A missing or late sample leaves that observation unknown.

The all-empty check also reads the current process’s lifecycle log after
the samples or on engine exit. `branch_reached` identifies the requested
event. `branch_not_reached` requires positive evidence of another outcome,
`quit_termination_accepted` or `quit_downloads_cancelled`. Missing, conflicting
or unreadable entries produce `branch_unverified`. Check the external log
even when the local read succeeds. An engine exit alone cannot identify
the branch. If the external log lacks evidence, leave the branch unverified.

After both samples the check flushes the store and reads the window IDs
from SQLite. Require only A and B at `kept_after_quit`. The check sends a
synthetic ⌘N keyDown to `NSApp.mainMenu.performKeyEquivalent`. Inspect
`cmd_n.app_active` and require `handled=true` and a new key window C with
a distinct ID. A handled shortcut can still lead to `new_window_timeout`.
The check selects a different sidebar tab in C and sends a synthetic ⌘T
keyDown through `NSApp.sendEvent`. Neither shortcut uses HID posting. Require
`selection.responded=true` with the requested page presented, then
`command.responded=true` and `key=true` for the new-tab bar. It submits no URL.
Require A, B and C at `kept_with_new_window` and only A and B at
`kept_after_close` after closing C individually. Each read follows a flush.

Require `complete`, `ok=true`, exit 0 and the external evidence above.
Exit 3 (`keep_missing`) means both regular windows were ready without Keep
at the 35 s deadline. Exit 1 indicates a failed check. Read the last phase
and any reason before attributing a failure to the product. Run Stay and
retry separately.

### Run five isolated cancellation checks

Use a disposable VM with an English desktop, jq, the login user's normal TMPDIR
and a signed ~/Ararat.app built with the updated Swift and the same engine.
Allow chrome://quit by policy. Run this in the logged-in GUI session without
interacting with the windows. Collect result.out and stderr for each fresh
profile and database under the printed directory.

```bash
set -eu
app="$HOME/Ararat.app/Contents/MacOS/Ararat"
run=$(mktemp -d "${TMPDIR%/}/closingall.XXXXXX")
echo "$run"
failed=0
for mode in command reusespace reusewindow recovery overlap; do
  d="$run/$mode"
  mkdir -p "$d/home"
  CFFIXED_USER_HOME="$d/home" "$app" --ararat-screen=downloads \
    --ararat-closing-all="$mode" --disable-features=SystemNotifications \
    --use-mock-keychain --user-data-dir="$d/profile" --ararat-db="$d/workspace.sqlite" \
    >"$d/result.out" 2>"$d/stderr" &
  pid=$!
  wait "$pid" || failed=1
  jq -se --arg mode "$mode" --argjson pid "$pid" \
    'length == 1 and (.[0] | .case == $mode and .pid == $pid and .ok == true and .exit == 0)' "$d/result.out" || failed=1
done
test "$failed" = 0
```

Each process must exit 0 and jq must print true. In every case except overlap,
A and B each start one loopback download in the same profile. Both remain
paused and blocking after Continue Downloading. Expect [true,false] in
wait_A.events and wait_B.events with trying_to_quit, closing_all and closing
all false. The lifecycle array must show origin=engineAttemptExit followed by
quit_downloads_cancelled from this PID between dispatch and cleanup. Missing
logs fail the check. On success both downloads are cancelled before teardown.

- `command` commits chrome://quit in the new-tab command bar. After Continue
  Downloading, expect one additional chrome://downloads row, all original IDs and URLs
  and zero quit rows. Both windows together must have exactly one Downloads
  tab. A must select that item in storage and on screen. Every native tab
  must match a stored item, live ID and owner. Reject empty URLs and quit
  tabs. Existing unloaded rows need no live tab.
  At `tabs_modal`, A must select the only added row. Its stored URL is
  chrome://quit and its item and live ID must match a native tab in A.
  The stored owner and native URL can still be empty.
  At `tabs_3s`, A must select Downloads with that same item and live ID.
  The original core rows must be unchanged. B must keep its original
  selection and active tab in `default`.
  Check `command_issue` for `missing modal quit tab`, `command item changed`
  or `command live changed` even if `quit_reached` is true.
- `reusespace` and `reusewindow` run the same command in A. The fixture first
  opens Downloads in space `closing-downloads` in A or B, respectively.
  Both windows return to their ordinary tabs in `default` before quit.
  Expect `reuse_ready` and `reuse_owner_preserved` to be true. At three seconds
  the original owner must be frontmost and key, showing that space with
  `reuse_item` selected and active. Check `tabs_3s_reuse` for matching
  `space` and `stored_space`, two Default profiles and `focus_ok` true.
  Ownership is checked at the five sample times only. At three seconds
  `other_ok` must be true. The other window (B for `reusespace`, A for
  `reusewindow`) must show `default`. Its stored selection, snapshot selection
  and active tab must all point to its original ordinary tab.
  The three live tabs must retain their IDs, owners and URLs. Unloaded rows
  stay unloaded. No row may appear or disappear.
- `recovery` uses checkNavigate with current to call Chromium's Navigate. The
  tab count and IDs must stay unchanged with zero quit rows. Both windows open
  another tab and reselect the original, checking live and persisted selection.
  Quit from the command bar adds appkit_terminate then quit_downloads_cancelled.
  Both retry_A.events and retry_B.events must be empty. Closing B leaves only A
  in kept_after.
- `overlap` identifies A's beforeunload alert before starting B's close.
  Cancel A while both are closing. Both see [false] and only B stays
  closing with a distinct alert. Immediately before clicking Leave in B,
  the fixture selects B's item in A's store. It requires `selection_result`
  and both `transfer_before.selected` and `transfer_before.snapshot_selected`
  to equal `source_item`. A must show the item's space and remain open,
  and B must still own `source_live`. Leave in B must
  transfer the same live tab (source_live equals transferred_live) to A and
  leave only A's window record.

The command and reuse checks record actual URLs. Use only the isolated profiles above.
Compare `tabs_baseline`, `tabs_modal` (before clicking), `tabs_immediate`,
`tabs_1s` and `tabs_3s` by monotonic time `at`. The last two samples start
one and three seconds after the click begins. Both require `continued_at > 0`.
The last sample
decides `tab_records_ok` and `native_ok`. Compare `added` and `removed` IDs,
`core` by item and `native` by window, including URLs and categories. Check
`native_only` for live IDs without a stored item. A `matched` binding checks
identity only. Compare URLs separately. An `unmapped` row can be unloaded.
Every core row must be `matched` or `unmapped` at `tabs_3s`. A `missing_native`
or `mismatch` binding fails the check even on an original row.

The check writes a unique `lifecycle_marker` immediately before the first quit action.
Only events after that marker in log order count, including on retry. A missing marker fails the check.
Compare `lifecycle_started` (UTC before the marker) with `lifecycle_entries` (all lifecycle
timestamps and messages for this process before filtering). The latest read reports
the total entry count in `lifecycle_entry_count` and the first entry's time in `lifecycle_first`.
For missing logs inspect `lifecycle`, `lifecycle_missing`, `lifecycle_reads`,
`lifecycle_reading` and `wait_answers` in the result, including watchdog failures.
For overlap compare `transfer_before`, `transfer_at_close` and `transfer_after`.
Once B closes, the check replays any pending key selection and records
`transfer_after_replay` immediately. `a_has_live` checks
the source item and live ID in A. `store_live_window` must equal A.
Selection can return to A's original tab at close. If the transfer remains incomplete,
`transfer_issue` reports `selection_changed_and_unowned_at_close` when A had changed
selection and the item had no owner at close. Otherwise it reports `live_missing_in_A`
or `owner_mismatch`. The field clears on success.

Check `has_parent_A` and `has_parent_B` for each alert's parent or sheet parent.
Match Leave and Cancel (Esc) to the parent window. For parentless alerts,
identify A before starting B's close. The check tracks alert_A and alert_B
separately even when B appears before Cancel in A (early_B).

On failure, compare step and wait with the last `ararat-trace: closing-all`
line in stderr. At ready, is_key, app_active and key_window describe focus.
rows_nil indicates a failed read. If rows_nil is false, urls_nil indicates
invalid item data. The check reactivates A until it becomes key.
After startup the watchdog reports the latest step and attempts. If
tick_started exceeds tick_finished (seconds since boot), the last tick
had not returned when the watchdog took its snapshot.
The same clock timestamps action_started, action_finished and watchdog_at.
An action_started greater than action_finished means the operation named
by action was still running. A nested operation temporarily replaces its
caller in this record. Compare watchdog_at with tick_finished to see how
long ago the last tick returned. Ticks can continue inside a modal loop.

Holding the handoff itself, the no-browser g_ararat_reopen branch, nested quit,
IDC_EXIT and extension app windows remain unverified. The existing Chromium
test WaitForDownloadsCancelsOnlyAnAnnouncedQuit substitutes the shared NO
result of both Wait paths.
