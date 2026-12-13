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
- `feat/pip` and `feat/mediaplayer` are not merged. PiP passed every phase on the video-only clip (VM run pip4, `reports/pip-implementation-4.md`). Audio output hangs in the lume guest itself, so checks that play sound cannot pass in the VM ([VM checks](vm-checks.md#full-vm-gate-criteria), `reports/audiohang-result.md`).
- Round 3 (owner approved 2026-12-11) lists the open units: `~/.config/herdr-agent-team/ararat/envelopes/round3-orchestrator-1.md`.

## Next

1. Owner decisions open (§14): DRM, a date to verify Arc sign-in import, favicon drawing. The owner chooses between lume 0.10.0 with a null audio output and a Microphone grant for the host's lume process (`reports/audiohang-result.md`). Owner work: a VoiceOver pass on the Look popover, and the grain's strength on the real app (one gain on the tile's alpha, now 1, U24 part 2).
2. Measure on Arc: how long a dragged tab rests on a collapsed folder before it opens (now 0.6 s, ours, `folderHoverDelay`).
3. Phase 5's units (p5atc through p5docs) are in `develop`'s history, and the full VM suite passed on that tree. Next is the owner's hands-on check for Phase 5's workflow, then Phase 6.
4. Round 3's units, in the envelope's priority order.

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
- The Little Window check was unstable in the former `ararat-test` VM. On 2026-12-01, fresh-boot runs of main (`01fec145`) and `fix/winframe` failed at phase 1 (the visible Little Window never became key), and one branch run failed at phase 0 (seed page). Review's first main run after a fresh boot passed. Earlier branch runs reached the drag sequence at phase 28 and finished at phase 27 with `bar_gap_drag`, `bar_address_drag`, and `copy_drag_keeps_frame` failing. A separate run timed out waiting for the Little Window to become key at phase 28.
  The source of the earlier Local Network alert remains unknown. With fresh permission state on macOS 26.4, Ararat preview.8 (1063a8a9) showed no alert in six launches, and Chrome stable and Arc showed none on first launch.
  Review's HID ⌘N close-cascade comparison passed 0/2 on main (1063a8a9) and 0/2 on fix/newwindow, and both still failed with no dialog on screen. With Ararat frontmost and its window key, the fixture posted the CGEvent and AppKit received nothing. Review suspected Accessibility event-posting permission for freshly signed builds. HID checks now report `CGPreflightPostEventAccess()`. Rerun Little Window on `develop` in fresh `ararat-base` clones, then remove this entry.
- U10/U11: run the [quit cancellation checks](vm-checks.md#quit-cancellation) after rebuilding the engine.
  A host ignores a broadcast cancellation unless it saw the start of a quit. Staying on a page
  cancels quit even with an app window open. After a successful browsers-only close, a surviving
  empty host can still have `closing_all_` set. Check whether such a host remains visible.
- Verify that the AppKit traffic lights stay hidden after resizing and entering full screen.
- Harness sidebar: empty favorites keep both gaps above the space name (Arc's empty state unmeasured);
  a focused tile loses focus when the column count changes.
- Restoring an archived tab does not stamp the membership HLC; do it with the sync merge (phase 8).
- Little Window: Manage now opens the extension page in the Little Window's profile in the origin
  window. Verify `manage_extension_profile` in `screen-little-window@windows` on the VM.
  Two overlapping profile switches could leave two windows. A refused reopen is silent.
- Little Window shortcut: whether Carbon's exclusive answer covers another process is not verified on
  hardware.
- A failed click selection leaves the old split unreclaimed until the next key change.
- The [Sparkle VM check](vm-checks.md#sparkle-preview-update-and-relaunch) passed on macOS 27.2.1 and 26.4
  guests with the valid and the invalid feed (2026-12-13).
  The manual review checks (rebound and unbound Quit, Cmd+Q after a failed or
  cancelled Sparkle install, logout and restart) were not run.
- Not run on the VM (owner checks by eye): system accent change for native focus rings, Glass over
  contrasting wallpapers, Increase Contrast, the brightest opaque dark Look and gradient Looks (unit
  tests cover the last two).
- The sidebar keeps its Look when the window or app becomes inactive. The Dock screen check compares
  the tint and material across a real window switch and its return. The VM run is pending.
- Follow-ups: the history failure card lays out its title centred and its body without the icon inset;
  the downloads popover opens with a focus ring on Open in Library; aliaskey (a Chromium alias item keeps
  its key after the core command gives it away).
- The 15 GTests (`passwords_unit_tests`) are not linked into a test binary and were not run.
