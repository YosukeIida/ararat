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

The runners `guest-u16matrix.sh` and `guest-exitchecks.sh` are not in this
repository; they live in `~/.config/herdr-agent-team/ararat/design/vm/`. Start
each from SSH through `vm-run-in-console.sh`, staged beside
`vm-local-network-setup.sh`: `osascript` and `open` under SSH can prompt for
screen access on behalf of `sshd-session`. Rebuild and reinstall the helper
from step 1 when updating an existing guest. When the gate stops on a system
alert, dismiss it in the guest console before retrying. An immediate rerun
with the same build after the helper answers a live alert remains unverified.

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
