# Peek implementation status

Branch `feat/peek` merged `origin/develop` without conflicts in `3adc1df3`. The first-release decisions are in the English and Japanese design and architecture documents, committed in `4ed79ccb`.

## Swift and check source

- The Swift model retains one live preview handle per source and checks the active source and selection generation before promotion. The controller uses the same workspace row creation and rollback path as Little Window for Today placement.
- The AppKit card sits above the page and below the floating sidebar. It provides Back, Forward, Open as Tab, and close. General Settings stores the two trigger switches on the device, with both enabled by default.
- The routing model covers the approved meeting destinations and rejects host and path look-alikes. Chromium supplies the source, link activation and site comparison.
- `--ararat-screen=peek` exercises the mouse and key event paths, parked form and scroll state, same-page promotion into Today, Escape and source focus, release on source archive, and regular versus private history.

## Verification and remaining work

- Local `swift test --no-parallel` passed 1,034 tests across the application and UI test bundles. The focused Peek and General Settings tests passed again after the final card appearance changes. Local `cargo test` passed 530 tests.
- Native link routing and off-strip WebContents ownership still need implementation and verification. Chromium source access is on hold during the external-disk move. The engine syntax check, patch manifest, and `series-check --release` depend on that access.
- The VM check source is in place. Running it requires the orchestrator's approval after the rc15 work.
- The architecture table had marked native link-open checks as pending. The existing `screen-links` scenario and recorded passing run cover Command-click adoption, the link context menu, and popups. The architecture now records that coverage.
