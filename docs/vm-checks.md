# Local Network permission for VM checks

In `ararat-test`, the VM runner answers new Ararat Local Network prompts
with **Don't Allow**. The browser fixtures use loopback and data URLs. A
different executable can prompt again even with the same bundle ID and
signing certificate.

## Prepare the test base once

1. On the host, run `bash macos/scripts/build-vm-local-network-helper.sh OUTPUT_DIR SIGNING_IDENTITY`
   with a stable code-signing identity. Alternatively, build with `-` and
   re-sign the app with the guest's `ararat-test-sign` identity before
   installing it. Install the resulting bundle in the test base guest at
   `/Applications/Ararat VM Local Network Setup.app`.
2. Sign in as the usual test user in the guest's VNC console. In
   **System Settings → Privacy & Security → Accessibility**, add the helper
   with **+** and turn it on. Preserve the configured guest disk. Keep this
   installation and its signing identity across test runs.

## Run the checks

`guest-u16matrix.sh` stages the dev bundle (`net.iodine2.ararat`) and signs it
with `ararat-test-sign`. For a new CDHash it calls
`vm-local-network-setup.sh` in the guest's GUI session. The helper launches
the staged app with a scratch profile, workspace and mock keychain and
opens a URL on the guest's gateway. It presses **Don't Allow** on the
English Ararat Local Network alert and quits the setup instance before the
script records the CDHash under
`~/Library/Application Support/Ararat VM Checks/Local Network/`.

Both `guest-u16matrix.sh` and `guest-exitchecks.sh` require the staged
`vm-local-network-check.sh` and a recorded CDHash before any checks can
start. If setup fails, fix the reported issue and retry in the guest GUI
session. macOS can reuse a saved denial for a new CDHash. If no alert
appears, setup stops without recording the new hash. To run setup directly
for an unanswered build, use
`bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app`.

To allow Ararat to reach the LAN again, turn its switch on. To return to the
unanswered state on macOS 26.4, restore a guest snapshot taken before the
decision or use a fresh guest user. On macOS 27.2 and newer, remove the app
entry in Local Network settings. When you change or reset the decision,
delete that CDHash's record so the next run requires setup again.
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

When a key-window wait times out, `window_focus_at_failure` reports the foreign
foreground window and its owner if macOS provides them. If Ararat is in
front, it reports whether Ararat has a key window. `post_event_access`
records whether macOS permits HID event posting. Checks record it before
posting HID events, and key-window timeouts also report it when the check
has yet to post an event.
