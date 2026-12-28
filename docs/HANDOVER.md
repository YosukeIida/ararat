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

## Local Network on macOS 26.4

Keep Chromium's default `kAsyncDns` and the Local Network usage descriptions. With a new bundle
ID, the prompt appeared in both direct launches and neither LaunchServices launch.

Each run used a fresh 26.4 clone and the same ad hoc V3 ZIP (build 1000, `net.iodine2.ararat.lntest`,
SHA-256 prefix `f55147b4a656`). The PID pair is the main app and its Network Service child.
DNS counts are UDP sends and replies at `192.168.64.1:53`. The blocked count is OS notifications.

| Run | Launch | PIDs | DNS sent/received | Blocked | Prompt |
|---|---|---|---|---|---|
| 9zs | `open -n` | 1425 / 1878 | 12/11 | 0 | No |
| 9zu | `open -n` | 1398 / 1621 | 12/12 | 0 | No |
| 9zl (V3) | Direct | 1379 / 1612 | No NetLog | 3 | Yes |
| 9zv | Direct | 1362 / 1605 | 12/12 | 5 | Yes |

In each of the three NetLogs, all four lookups of `update.googleapis.com` returned A and AAAA
records without system resolver fallback. Each run also had two IPv6 DNS send errors (`-109`).
V4 also prompted on direct launch but used a different ZIP with a changed SDK field.

In 9zw (ZIP SHA-256 prefix `fedf953e06e5`), `open -n` still prompted for `net.iodine2.ararat.preview`.
The base VM already had rules for this ID. The OS logged both a new path and a mismatch with
a cached executable UUID. We cannot separate their effects. A user might see the prompt again after an
update changes the UUID. We have not tested an update after a user answered the prompt or
established whether macOS normally asks again.

[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)
documents no supported reset for Local Network on 26.4. The remove button arrived in 27.2.
Keep the existing base. A separate clean image would require ongoing maintenance for two checks.

Chrome stable sent LAN DNS on direct launch without a prompt. Both browsers' Network Services
had their main app as the responsible process in separate probes. UUID cache timing also fails
to explain every run. The mechanism remains unknown.

Sparkle 2.10.1 opens the updated bundle through `NSWorkspace.openURL`. The two LaunchServices
runs with a new bundle ID suggest that Finder, Dock and Sparkle launches may avoid the prompt.
We did not measure those paths directly or repeat this comparison on hardware, on macOS 27.2.1
or with Developer ID-signed Ararat. Earlier 26.4 checks reported no prompt in six preview.8
launches (`1063a8a9`) or on the first launch of Chrome stable or Arc. Those runs lack comparable traces.

On macOS 27.2.1 the prompt also came back after it had been answered (TASK-293), on both 158
and 159. macOS starts blocking Ararat's DNS queries to the LAN once LaunchServices knows the
network helper, and then looks up the running app's path. Chromium hard-linked the main
executable into a new `code_sign_clone` directory on each launch. macOS can return that link,
find no decision for its path and ask again (`Found new path … allowing a new prompt` in
`nehelper`). The full suite hit this twice on 159 at `screen-commandbar`. Those runs have no
system log, so we infer the same cause. Later runs of the same list did not prompt.
`disable-code-sign-clone.patch` turns the link off, and `vm-local-network-prompt.sh`
([VM checks](vm-checks.md#local-network-permission-after-it-is-answered)) covers it. An ad hoc
copy with new bundle IDs and no saved decision, opened with `open -n`, was neither blocked nor
asked in 27 launches.

See `~/.config/herdr-agent-team/ararat/reports/` for `localnetwork-builds.md`, `localnetwork-chrome.md`,
`localnetwork-variants.md`, `localnetwork-responsibility.md`, `localnetwork-13.md`, `localnetwork-14.md`,
`localnetwork-15.md` and `normalpreview-11.md`.

## Known loose ends

- The owner removed `~/chromium-build/src/out/Dev` and `~/chromium-build-next/src/out/Dev`
  to tidy the Spotlight index. If `out/Dev` is missing in `~/chromium-build`, run
  `gen --dev` and then `build --dev` before running `smoke --dev`.
- `macos/Generated/` is a stale leftover (gitignored); delete when allowed.
- Swift Testing: a test that dispatches an NSEvent (`NSApp.sendEvent`, `window.sendEvent`) can end the whole test run with exit 0 and no failure. Pin event-dependent rules as pure helpers and cover the real click in a VM check. Use the serial test script to detect incomplete runs ([README](../README.md#development), [日本語](../README.ja.md#開発)).
- Review's HID ⌘N close-cascade comparison passed 0/2 on main (1063a8a9) and 0/2 on fix/newwindow, and both still failed with no dialog on screen. With Ararat frontmost and its window key, the fixture posted the CGEvent and AppKit received nothing. Review suspected Accessibility event-posting permission for freshly signed builds. HID checks now report `CGPreflightPostEventAccess()`.
- U10/U11: the [quit cancellation checks](vm-checks.md#quit-cancellation) passed on macOS 27.2.1
  and 26.4 guests at `8905eeda` (2026-12-13), except for a new tab opened with `chrome://quit`.
  At `e805688e`, both guests passed all five checks. Continue Downloading replaced the new
  tab with Downloads or selected the existing Downloads tab in its original window.
  No quit row remained.
  A host ignores a broadcast cancellation unless it saw the start of a quit. Staying on a page
  cancels quit even with an app window open. In 9zz6 (`42b83610`), macOS 27.2.1 and 26.4 each passed all
  24 exit checks. A browsers-only quit closed both regular windows, even when both were empty.
  Keep stayed visible. The ⌘N window reopened a former tab and accepted ⌘T.
- Little Window shortcut: whether Carbon's exclusive answer covers another process is not verified on
  hardware.
- The [Sparkle VM check](vm-checks.md#sparkle-preview-update-and-relaunch) passed on macOS 27.2.1 and 26.4
  guests with the valid and the invalid feed (2026-12-13).
  In 9zd (`a5496962`, 2026-12-13), both `stay` and `leave` passed on 27.2.1. On 26.4, the Local Network
  prompt blocked foreground activation, so both checks were inconclusive (exit 3).
  Record these as unverified due to the VM environment, separately from failures. This base
  has existing Preview rules and prompted even via LaunchServices in 9zw. Keep the direct
  launch of build 1000. If `alert-blocked.log` shows
  `ax=false` and `prompt=unknown`, verify the wording against the guest VNC frame.
  The [rebound and unbound Quit checks](vm-checks.md#quit-shortcuts-and-confirmation)
  passed on both versions at `6ba8ca76`. Manual checks remain for physical keys,
  Cmd+Q after a failed or cancelled Sparkle install, logout and restart.
- Not run on the VM (owner checks by eye): system accent change for native focus rings, Glass over
  contrasting wallpapers, Increase Contrast, the brightest opaque dark Look and gradient Looks (unit
  tests cover the last two).
- The 15 GTests (`passwords_unit_tests`) are not linked into a test binary and were not run.
