# Peek implementation status

Branch `feat/peek` merged `origin/develop` without conflicts in `3adc1df3`. The first-release decisions are in the English and Japanese design and architecture documents, committed in `4ed79ccb`.

## Implementation

- The Swift model retains one live preview handle per source and checks the active source and selection generation before promotion. A refused insertion discards the provisional Today row and its Archive entry. Little Window now uses the same cleanup.
- The AppKit card sits above the page and below the floating sidebar. It provides Back, Forward, Open as Tab, and close. General Settings stores the two trigger switches on the device, with both enabled by default.
- The Chromium patch identifies trusted primary anchor clicks and asks the host before starting a source navigation. For an eligible `_blank` link, the host adopts Chromium's new WebContents. The host binds a live preview to its source document and inserts the same TabModel on promotion.
- The routing model covers the approved meeting destinations and rejects host and path look-alikes. Chromium supplies the source, link activation and site comparison. Preview hooks currently apply to activations from the outermost page. Frame-initiated links retain Chromium's routing.
- `--ararat-screen=peek` exercises the mouse and key event paths, parked form and scroll state, same-page promotion into Today, Escape and source focus, release on source archive, and regular versus private history.

## Verification and remaining work

- Local `swift test --no-parallel` passed 1,035 tests across the application and UI test bundles, including the regular and private rollback cases. Local `cargo test` passed 530 tests.
- The Peek patch applied to 16 files from the pinned public Chromium commit, with the existing translation hunk applied and its baseline checksum verified. The manifest was regenerated from those patched bytes and the repository layer. The hold on the moving Chromium tree leaves `clang -fsyntax-only` against the actual build database and `series-check --release` pending.
- The VM check source is in place. Running it requires the orchestrator's approval after the rc15 work.
- The architecture table had marked native link-open checks as pending. The existing `screen-links` scenario and recorded passing run cover Command-click adoption, the link context menu, and popups. The architecture now records that coverage.
- The design note described Little Window as rolling back its refused handoff. The old close path put the provisional Today row in Archive. Both handoffs now share the discard path.
