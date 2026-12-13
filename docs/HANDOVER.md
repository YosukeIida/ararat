# Handover

Session handover for the Ararat track. Overwritten each time; history lives in git.
Read `AGENTS.md` and `docs/architecture.md` first.

## State

- E2E checks run in disposable clones of `ararat-base`. The `ararat-test` VM is gone. Run and staging steps are in [VM checks](vm-checks.md#run-the-checks). Design's `exit.sh` passes `TOOLCHAINS` because xcrun stopped resolving the installed Metal toolchain (2026-11-10).
- Seats never write to `~/chromium-build` (Codex's sandbox refuses it): design runs apply, gen, build
  and the checks at each unit's exit. Run `macos/scripts/build-core.sh` in the plain devshell; Xcode's
  environment (README's `xc`) is for `swift` only. A new worktree needs `direnv allow` before a seat
  uses it. Engine scripts need the system PATH and `/bin/bash` 3.2. From the worktree root, run
  `mkdir -p .scratch` and then
  `env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin TMPDIR="$PWD/.scratch" /bin/bash engine/scripts/<cmd>`.
  Test and check launches use `--use-mock-keychain` with disposable profiles. Normal Preview startup
  uses its real Safe Storage Keychain item.
- An inherited `CARGO_TARGET_DIR` could put the core outside the directory UniFFI reads.
  Spaces in the checkout path alone did not reproduce the error. Since 3f8525fc,
  `build-core.sh` sets the target directory to `core/target`.
- Round 2 is merged into `develop`: Gate 3 (profile deletion, its resume race fix, Cancel Deletion, the Peek input-router wait) and `fix/folderrelease`. Results: `~/.config/herdr-agent-team/ararat/reports/round2-orchestrator-*.md`.
- The nine Round 3 assignments are complete. Arc measurements and verification
  with a real translation model remain open in the Round 3 record.
  See `~/.config/herdr-agent-team/ararat/reports/round3-status.md`.
  `develop` includes `feat/pip` at `e63a8a29` and `feat/mediaplayer` at `f5ebbf15`.
- `vm-unit.sh` starts lume with [`--audio-device null-output`](vm-checks.md#full-vm-gate-criteria).
  The audio and video checks for `pip` and `mediaplayer` (`variant=av`) passed on
  macOS 27.2.1 and 26.4 at `develop` commit `60833334` (`vmq/9o`). The runner
  rejected the output directory in `vmq/9k` before testing the same bundle.
  Both checks also passed on 26.4 with `null-output` on 2026-12-11 (`data/av11.log`).
- `screen-fullscreen` passed on macOS 27.2.1 and 26.4 at `8d15ec36`. The AppKit
  traffic lights appeared in browser fullscreen and stayed hidden in a normal
  window, including after resizing and after each fullscreen exit.
- On 2026-12-13, `little-window@windows` and `screen-little-window@windows` passed on
  macOS 27.2.1 at `68e74154` and `2bc604c2`, and on both 27.2.1 and 26.4 at
  `6d56bab2`. The focus and drag failures from the retired `ararat-test` VM did
  not recur in those runs. The screen check passed `manage_extension_profile`,
  `profile_switch` and `external_window_order` on both systems at `6d56bab2`.
- `screen-dock` verified the sidebar tint and material before, during and after a
  window switch on macOS 27.2.1 (`6ebab5d7`) and 26.4 (`base264-all`).

## Next

1. Owner decisions open (§14): DRM, a date to verify Arc sign-in import, favicon drawing. Owner work: a VoiceOver pass on the Look popover, and the grain's strength on the real app (one gain on the tile's alpha, now 1, U24 part 2).
2. Measure on Arc: how long a dragged tab rests on a collapsed folder before it opens (now 0.6 s, ours, `folderHoverDelay`).
3. Phase 5's units (p5atc through p5docs) are in `develop`'s history, and the full VM suite passed on that tree. Next is the owner's hands-on check for Phase 5's workflow, then Phase 6.

## Known loose ends

- **Quit cancellation from a new tab** needs a separate product fix. On
  macOS 27 and 26.4 at `3eadf7eb`, Continue Downloading after `chrome://quit`
  left a selected quit row and raised the stored tab count from three to five.
  A's active item matched the selection on 27 and was empty on 26.4. The
  second added URL and its live binding were not captured. Check whether
  ShowDownloads opened another tab. The intended behavior is to reuse the
  new empty WebContents as for an NTP or about:blank, including the empty
  URL case on Option+Return. Expect one Downloads tab selected in A and
  no quit row. Compare both windows with the core in the
  [command check](vm-checks.md#run-three-isolated-cancellation-checks).
- The owner removed `~/chromium-build/src/out/Dev` and `~/chromium-build-next/src/out/Dev`
  to tidy the Spotlight index. If `out/Dev` is missing in `~/chromium-build`, run
  `gen --dev` and then `build --dev` before running `smoke --dev`.
- `macos/Generated/` is a stale leftover (gitignored); delete when allowed.
- Swift Testing: a test that dispatches an NSEvent (`NSApp.sendEvent`, `window.sendEvent`) can end the whole test run with exit 0 and no failure; pin event-dependent rules as pure helpers and cover the real click in a VM check.
- The source of the earlier Local Network alert remains unknown. With fresh permission state on macOS 26.4, Ararat preview.8 (1063a8a9) showed no alert in six launches, and Chrome stable and Arc showed none on first launch.
- Review's HID ⌘N close-cascade comparison passed 0/2 on main (1063a8a9) and 0/2 on fix/newwindow, and both still failed with no dialog on screen. With Ararat frontmost and its window key, the fixture posted the CGEvent and AppKit received nothing. Review suspected Accessibility event-posting permission for freshly signed builds. HID checks now report `CGPreflightPostEventAccess()`.
- U10/U11: the [quit cancellation checks](vm-checks.md#quit-cancellation) passed on macOS 27.2.1
  and 26.4 guests at `8905eeda` (2026-12-13), except the new-tab `chrome://quit` case above.
  A host ignores a broadcast cancellation unless it saw the start of a quit. Staying on a page
  cancels quit even with an app window open. After a successful browsers-only close, a surviving
  empty host can still have `closing_all_` set. Check whether such a host remains visible.
- Harness sidebar: empty favorites keep both gaps above the space name (Arc's empty state unmeasured).
- Restoring an archived tab does not stamp the membership HLC; do it with the sync merge (phase 8).
- Little Window shortcut: whether Carbon's exclusive answer covers another process is not verified on
  hardware.
- The [Sparkle VM check](vm-checks.md#sparkle-preview-update-and-relaunch) passed on macOS 27.2.1 and 26.4
  guests with the valid and the invalid feed (2026-12-13).
  After Stay, Cmd+Q showed confirmation on 27.2.1. On 26.4 UserNotificationCenter
  blocked foreground activation in both `stay` and `leave`. The updated runner
  reports this as inconclusive (exit 3). If `alert-blocked.log` shows
  `ax=false` and `prompt=unknown`, verify the wording against the guest VNC frame.
  The [rebound and unbound Quit checks](vm-checks.md#quit-shortcuts-and-confirmation)
  passed on both versions at `6ba8ca76`. Manual checks remain for physical keys,
  Cmd+Q after a failed or cancelled Sparkle install, logout and restart.
- Not run on the VM (owner checks by eye): system accent change for native focus rings, Glass over
  contrasting wallpapers, Increase Contrast, the brightest opaque dark Look and gradient Looks (unit
  tests cover the last two).
- Follow-ups: the history failure card lays out its title centred and its body without the icon inset;
  the downloads popover opens with a focus ring on Open in Library; aliaskey (a Chromium alias item keeps
  its key after the core command gives it away).
- The 15 GTests (`passwords_unit_tests`) are not linked into a test binary and were not run.
