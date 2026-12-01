# Local Network permission for VM checks

Pre-answer the Local Network alert on every newly staged, signed build in
the `ararat-test` guest. A different executable can prompt again even with
the same bundle ID and signing certificate. Choose **Don't Allow**. The
browser fixtures use loopback and data URLs.

1. In the guest, use the same login user, bundle ID, and signature as the
   runner. The dev bundle ID is `net.iodine2.ararat`. Keep the guest's
   `ararat-test-sign` identity when staging new builds.
2. Copy `macos/scripts/vm-local-network-setup.sh` into the guest. From the guest
   console run `bash vm-local-network-setup.sh /path/to/staged/Ararat.app`
   after signing. It launches that bundle through LaunchServices with a scratch
   profile, workspace and mock keychain, and opens a URL on the guest's gateway.
   Choose **Don't Allow** if macOS prompts.
3. Verify the staged Ararat's switch is off in System Settings → Privacy &
   Security → Local Network. Quit the setup instance, then run the checks with
   the same signed app and fresh scratch data.

To allow Ararat to reach the LAN again, turn its switch on. To return to the
unanswered state on macOS 26.4, restore a guest snapshot taken before the
decision or use a fresh guest user. On macOS 27.2 and newer, remove the app
entry in Local Network settings. [Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

When a check fails, `window_focus_at_failure` reports the foreign foreground
window and its owner if macOS provides them. It also reports whether Ararat
had a key window when focus returned to the app. Use the accompanying check
phase to see which wait was in progress.
Checks that use the HID event tap also report `post_event_access`, the result
of `CGPreflightPostEventAccess()` before posting.
