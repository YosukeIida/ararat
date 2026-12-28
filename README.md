# Ararat

A macOS browser on Chromium with an Arc-style workflow. Stable and Preview builds
are available.

The name comes from Mount Ararat, where Noah’s ark came to rest. “Ark” sounds
like “Arc”, the browser whose workflow Ararat follows.

Licensed under GPL-3.0 (`LICENSE`).

## Installing Ararat

Stable and Preview require macOS 15 or later. Install either or both Homebrew casks.

```sh
brew install --cask yosukeiida/casks-personal/ararat
brew install --cask yosukeiida/casks-personal/ararat-preview
```

Stable (`Ararat.app`) and Preview (`Ararat Preview.app`) can run side by
side. Each keeps its own browser data and settings. To bring Arc data into
Preview, import it from Preview's Settings.

Download the Stable build marked **Latest**, or choose a **Pre-release** to try
the Preview channel ahead of Stable. [GitHub Releases](https://github.com/YosukeIida/ararat/releases)

Unzip the download and move the app to `/Applications`. Releases are signed
with Developer ID and notarized by Apple, so they open without extra steps.
Gatekeeper blocks older releases that are ad-hoc signed. For those, remove the
quarantine attribute in Terminal.

```sh
xattr -dr com.apple.quarantine /Applications/Ararat.app           # Stable
xattr -dr com.apple.quarantine "/Applications/Ararat Preview.app" # Preview
```

## Dangerous sites and downloads

Ararat does not warn you about phishing or malware sites, and it does not check
downloads against a list of known threats. Google Safe Browsing, which Chrome
uses for this, is off, so Ararat sends no download details to it. macOS still
checks downloaded apps when you first open them.

## Development

The design is in `docs/architecture.md`. The dev shell (`nix/flake.nix`, loaded by direnv) provides the Rust toolchain, and Node.js, Ghidra and a JDK for REA (`~/workspace/github.com/morluto/rea`, after `npm ci && npm run build` there). It also points `DEVELOPER_DIR` at nix's apple-sdk, which hides Xcode's `swift` and `swiftc`, so Swift and REA run through the `xc` function below.

```sh
(cd core && cargo test)                 # core tests
xc() { env -u SDKROOT DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer "$@"; }
macos/scripts/build-core.sh             # build the core and regenerate the Swift bindings
(cd macos && xc swift run AraratHarness) # sidebar harness on a synthetic Arc sidebar
(cd macos && xc swift run AraratHarness --check path/to/StorableSidebar.json)
mkdir -p .scratch
(cd macos && xc swift run AraratHarness --db ../.scratch/ararat.sqlite)
printf 'space 1\nselect tab-a\nstate\n' | (cd macos && xc swift run AraratHarness)   # drive the harness without the pointer
xc node ~/workspace/github.com/morluto/rea/scripts/rea.mjs doctor   # REA with the devshell's Ghidra
```

After `macos/scripts/build-core.sh`, run `xc /usr/bin/ruby macos/scripts/test-swift.rb .scratch/swift.log` from the repository root to run all Swift tests serially. The script overwrites the log with the output and exit status. It checks Swift Testing and XCTest separately against `swift test list` from the same build. Swift Testing counts explicit skips in its total. Missing tests or summaries fail the check even if Swift exits with status 0. Run `/usr/bin/ruby macos/scripts/test-swift.rb --self-test` to check the log parser alone.

The harness reads `space <index>`, `select <row id>`, `state`, `width`, `reset-width`, `sidebar`, `toggle-sidebar`, `close <row id>`, `create-space <name>`, `archive-search <text>`, `archive-delete <id>`, `library [close]`, `restore <id>` and `quit` on stdin and answers each on stdout; a rejected `select` or `close` answers with an error line. End of input does not quit. `--headless` runs the stdin protocol with no window, menu or activation (used by the tests). ⌘W closes the selected Today tab or split; with `--db` the close is saved. Without `--db` the harness uses a database in `TMPDIR` and deletes it on quit, SIGINT or SIGTERM. `width` reports the current sidebar width in points as `ok <width>`; `reset-width` restores 173 pt and replies `ok 173`. Drag the sidebar's right edge to resize it between 164 and 500 pt, or use View → Reset Sidebar Width to restore 173 pt. Dragging the pointer left of 81 pt hides the sidebar and leaves its width at 164 pt. Width is kept per window in memory only. `sidebar` reports `ok docked`, `ok hidden` or `ok floating`; `toggle-sidebar` switches between docked and hidden and reports the resulting state. View → Toggle Sidebar (⌘S) does the same. While hidden, dwelling at the window's left edge reveals a floating sidebar. Before any row is selected, the floating sidebar stays shown; selecting a row enables the pointer and deactivation hiding rules. Sidebar state is not persisted. Main-thread stalls over 100 ms are written to stderr as `hitch <ms> ms`.

`--db <path>` names the SQLite workspace the harness works in. If it has no spaces, the harness imports the bundled synthetic fixture, or a sidebar file supplied as an additional argument, and flushes it to disk. Later runs load the stored workspace without importing again. The harness flushes on quit and reports errors to stderr. Without `--db` the harness works in a temporary database in `TMPDIR` and deletes it on quit. Edits go through `WorkspaceAdapter` to that database, so with `--db` they survive a later run.
