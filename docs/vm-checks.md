# Local Network permission for VM checks

In `ararat-test`, the VM runner answers new Ararat Local Network prompts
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
3. In **System Settings → Privacy & Security → Screen & System Audio Recording**,
   add the dev bundle (`net.iodine2.ararat`) signed with `ararat-test-sign` and
   turn it on. Screen capture by runners started with `vm-run-in-console.sh`
   relies on this grant. Preserve the configured guest disk and both signing
   identities across test runs.
4. Turn off screen lock for the test user. In `ararat-test`, run
   `bash vm-local-network-setup.sh --prepare-console` as `lume` after staging it
   beside `vm-run-in-console.sh`. The command disables the screen saver and
   verifies that the screen saver and screen lock are both off.

## Run the checks

Run the display preflight on the host before starting the VM suite.
Pass the host runner and its arguments after `--` so it starts only when
the preflight passes.

```sh
uv run --script macos/scripts/vm-display-preflight.py -- /bin/zsh RUNNER [ARGS...]
```

The preflight logs the `ararat-test` boot time and checks that `lume` is
logged in on the active console. The signed helper checks for alerts before
console setup and again after the temporary marker changes from red to blue.
The host opens a VNC connection for each frame capture and must see both
colors in order. A frozen display stops the suite even if SSH works.
Host-side capture requires no Screen Recording permission. Run with
`--self-test` to verify frame detection and failure reporting without a guest.

`guest-u16matrix.sh` stages the dev bundle (`net.iodine2.ararat`) and signs it
with `ararat-test-sign`. Stage `vm-run-in-console.sh` beside
`vm-local-network-setup.sh`. From SSH, start each guest runner with
`bash vm-run-in-console.sh TIMEOUT_SECONDS /bin/zsh RUNNER [ARGS...]`. The
temporary LaunchAgent starts the runner in the console session and
returns its output and exit status. This keeps screen capture initiated by
the runner out of the SSH process tree.

Each runner invokes the staged `vm-local-network-setup.sh` before starting
checks. The helper launches the staged app with a scratch profile,
workspace and mock keychain, opens a URL on the guest's gateway and quits
the setup instance when done.

The signed helper inspects the on-screen windows at the start of the gate
and again after a probe. The gate uses the same console wrapper to launch
the helper through LaunchServices. Both `osascript` and `open` under SSH
can prompt for screen access on behalf of `sshd-session`. Rebuild and
reinstall the helper from step 1 when updating an existing guest.

The gate requires `lume` on the active console. It stops the suite when it finds a window owned by
`UserNotificationCenter`, `CoreServicesUIAgent` or the Command Line Tools
installer. It reports the owner and title, using `unavailable` when macOS
withholds the title. Dismiss the alert in the guest console before retrying.
For an additional check before or after a case, run
`bash vm-local-network-setup.sh --check-alerts` as `lume`, from the guest
console or over SSH.

The setup probe and VM check launches pass
`--disable-features=SystemNotifications` to keep Chromium's native
notification setup out of the guest checks.

After checking the screen, the gate reads the Mach-O UUID of the staged
bundle's main executable. A UUID with a valid record needs no new probe. For
an unrecorded UUID, the gate requires one of these observations from the
current run.

1. The helper presses **Don't Allow** and sees the English Ararat alert close.
2. The live log shows `nehelper` receiving the UUID for `net.iodine2.ararat`
   and applying the saved denial on the same thread.
3. The guest gateway returns a TCP SYN-ACK or RST-ACK that matches the probe's
   SYN to the port chosen for this launch. The helper reports no alert, and the
   live log contains no Ararat alert between the run's start and finish markers.

The third condition uses `tcpdump` on the guest's IPv4 default-route interface.
The default Lume test account uses the same `sudo -S` convention as the VM
runner. If capture is unavailable, the first two conditions still apply.
An observed alert without a confirmed response fails the gate. The gate also
fails if it lacks fresh evidence for an unrecorded UUID or if the record is
unreadable, malformed, or owned by another user. The console user must also own
the record directory, which must lack group and other write permissions.

On December 4, 2026, the Chromium 158 `out/Dev` probe received TCP resets
from the gateway in `ararat-test`. Local Network privacy did not mediate that
probe. The capture showed neither an Ararat `nehelper` event nor an alert.
The reason remains unexplained.

In `ararat-test` on macOS 26.4, the same build passed on a saved-denial message
once. Later runs hit the UUID cache without another denial message, and the
first run after a guest reboot also produced no new evidence. The gate saves
one record per verified UUID in the guest user's
`~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/`. This keeps the
records on the same guest disk as `nehelper`'s system UUID cache under
`/Library/Preferences/` and lets the console user write them without elevation.
Recreating the guest from a clean image discards both.

Each record contains the UUID on its first line and the evidence on
its second line. A manual recovery record has a third line, `Source: /absolute/guest/path`,
optionally followed by a space and a parenthesized note. Keep the archived
evidence log at that readable file path for as long as the recovery record is used.

To run the gate manually as `lume` in the guest, use
`bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app`.

If you change Ararat's Local Network decision in the guest, clear the gate
records with `rm -rf ~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate`
so the next check requires fresh evidence. To allow Ararat to reach the LAN
again, turn its switch on. To return to the unanswered state on
macOS 26.4, restore a guest snapshot taken before the
decision or use a fresh guest user. On macOS 27.2 and newer, remove the app
entry in Local Network settings.
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

When a key-window wait times out, `window_focus_at_failure` reports the foreign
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
Jump limits use the spring's expected displacement over each observed
interval, allowing one refresh period of timing uncertainty at each endpoint.
At onset, an observed slot that exactly matches the presentation value
sampled before the spring transaction was submitted is treated as pre-start.
The check assumes this slot still shows the old frame. A one-slot flash of
the destination space at rest would produce the same sample. The check accepts
this ambiguity because content, geometry, and the spring share a single
Core Animation commit (`0ec11afd`).
At most one onset slot can use that value. The next slot must be observed
and show movement. The pre-start observation is excluded from the jump and
monotone-approach checks. A missing required slot makes the outcome inconclusive
when no other condition fails. Repeat an inconclusive check once per case per
full gate. A second inconclusive result counts as a failure.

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

Simulated Touch ID (`screen-passwords-touch-id`) requires the dev-check
engine. For a release engine, report this case as `engine-inapplicable`
and exclude it from the failure count.

## Tab focus

`screen-keyboard` checks that the successor tab's renderer gains focus after
closing the active tab. The check waits for focus before requesting fullscreen.
`screen-split-focus` checks that typing reaches the newly selected pane after a
sidebar selection and after closing a command panel that stayed key during the switch.

For the interactive check, open two pages with autofocus inputs. Switch tabs
and type without clicking the page. Return to the first tab and verify that
typing resumes in its input. Repeat in a private window. In Little Window,
open a page with an autofocus input and verify that it accepts typing on arrival.

Switch the selected tab while the Find bar owns the keyboard and verify that
typing still edits the Find query. Repeat with the command bar and with the
sidebar URL button's Edit URL mode. While each editor is open, keep it open
across the switch and verify that the next keystroke reaches that editor.
Dismiss the panel and verify that subsequent typing reaches the selected page.

## Live-alert verification

On December 3, 2026, on the existing `ararat-test` guest (macOS 26.4),
`nehelper` displayed a Local Network alert for the signed dev bundle. The
helper chose **Don't Allow**, the alert closed, and the gate exited 0.
This run is the verification of the helper's response to a live alert.
The log timestamp is in UTC.

```text
2026-12-03 04:55:41.564 I  nehelper[227:5a1e] [com.apple.networkextension:] Showing local network alert for net.iodine2.ararat even though not in the foreground
Local Network gate passed: helper chose Don’t Allow.
```

The current guest has applied a saved denial for some new UUIDs and displayed
an alert for another. Design accepted the recorded alert response as verification
and skipped the fresh-guest test. An immediate rerun with the same build after
the helper answers remains unverified.

## Safe Storage startup

With the candidate app staged in the disposable `ararat-test` VM, run this in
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

For the first-launch check, use a clean GUI account or an ad-hoc-signed scratch copy with fresh bundle IDs in `ararat-test`. Register the copy with LaunchServices before launching so Notification Center can resolve the app name and icon. Use separate scratch profile and workspace paths and pass `--use-mock-keychain`. Leave `SystemNotifications` enabled. Capture `usernoted` with `log stream --level info --predicate 'process == "usernoted"'`, then run `bash macos/scripts/check-notification-permission-log.sh <log> <test app bundle ID>`. Capture the single banner with the Ararat name and icon, then dismiss it without granting permission.
