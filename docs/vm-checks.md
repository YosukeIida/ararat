# Local Network permission for VM checks

Pre-answer the Local Network alert on every newly staged, signed build in
the `ararat-test` guest. A different executable can prompt again even with
the same bundle ID and signing certificate. Choose **Don't Allow**. The
browser fixtures use loopback and data URLs.

1. Use the same guest login user and the same signed bundle for setup and
   checks. The dev bundle ID is `net.iodine2.ararat`. The guest runner
   `guest-u16matrix.sh` stages the bundle and signs it with `ararat-test-sign`.
2. For a new CDHash, `guest-u16matrix.sh` and `guest-exitchecks.sh` stop before
   launching any checks and print the setup command. Run it in the guest's GUI
   session, for example
   `bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app`.
   The script launches that bundle through LaunchServices with a scratch
   profile, workspace and mock keychain, and opens a URL on the guest's gateway.
3. Choose **Don't Allow** if macOS prompts. Verify Ararat's switch is off in
   System Settings → Privacy & Security → Local Network. Quit the setup
   instance and type `denied` at the terminal prompt. The script records the
   CDHash under `~/Library/Application Support/Ararat VM Checks/Local Network/`.
   Rerun the checks with the same build and fresh scratch data.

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
