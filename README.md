<p align="center">
  <img src="macos/Resources/AppIcon.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Ararat</h1>

<p align="center">
  A Chromium-based Mac browser built around Arc’s workflow
</p>

<p align="center">
  <a href="https://github.com/YosukeIida/ararat/releases/latest"><b>Download for Mac</b></a> ·
  <a href="https://github.com/YosukeIida/ararat/releases">Release notes</a> ·
  <a href="#migrating-from-arc">Migrating from Arc</a> ·
  <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  <a href="https://github.com/YosukeIida/ararat/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/YosukeIida/ararat?label=version"></a>
  <img alt="macOS 15 or later, Apple silicon" src="https://img.shields.io/badge/macOS_15%2B-Apple_silicon-lightgrey">
  <a href="LICENSE"><img alt="GPL-3.0 license" src="https://img.shields.io/badge/license-GPL--3.0-lightgrey"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/window-dark.webp">
    <img src="docs/images/window-light.webp" width="860" alt="Ararat main window with favorites, a pinned folder, and Today tabs in the left sidebar next to an open article.">
  </picture>
</p>

Ararat is a Mac browser that keeps your tabs organized in a sidebar. Tabs are grouped into spaces where pinned tabs stay put, while unused Today tabs move to the Archive automatically after 12 hours.

It includes Split View, a command bar, Little Window, and Chrome extensions, and imports your Arc sidebar directly. Sync between Macs is end-to-end encrypted with no account required (using sync requires [running your own sync server](#sync)).

## Features

### Spaces and profiles

Separate work, home, reading, and other contexts into dedicated spaces, each with its own colors, pinned tabs, and folders. Because every space belongs to a profile with its own favorites and cookies, you can stay signed into different accounts on the same site. Switch spaces with <kbd>⌃1</kbd>–<kbd>⌃9</kbd>.

Today tabs left untouched for 12 hours move to the Archive automatically. Press <kbd>⇧⌘T</kbd> to bring back the most recently archived tab, or adjust the interval in Settings › Tabs.

### Split View

Drag a tab onto the page or press <kbd>⌃⇧=</kbd> to view pages side by side. When two panes aren’t enough, add more.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/split-view-dark.webp">
    <img src="docs/images/split-view-light.webp" width="760" alt="Split View with a route map in the left pane and a chapter outline in the right pane, both tabs grouped into a single row in the sidebar.">
  </picture>
</p>

### Command Bar

Press <kbd>⌘T</kbd> to open the command bar. Start typing to jump to an open tab, search browsing history, search the web, or look up a command.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/command-bar-dark.webp">
    <img src="docs/images/command-bar-light.webp" width="760" alt="Command Bar open over a page. Typing “tide” brings up a web search, two open tabs, and two pages from browsing history.">
  </picture>
</p>

### Little Window and Air Traffic Control

With Ararat set as your default browser, links opened from other apps can open in a Little Window. Close it when you’re done, or press <kbd>⌘O</kbd> to move the page into a space. Use Air Traffic Control to decide which sites open in which space.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/little-window-dark.webp">
    <img src="docs/images/little-window-light.webp" width="640" alt="A Little Window displaying a tide table, with a profile menu, the address, and an “Open in Studio” button along the top bar.">
  </picture>
</p>

### More features

- **Peek**: <kbd>⇧</kbd>-click any link to view it on top of the current page.
- **Video and audio**: Audio and video playing in another tab appear in the sidebar, and video can be moved into Picture in Picture.
- **Hidden sidebar**: Press <kbd>⌘S</kbd> to hide the sidebar; move the pointer to the left edge of the window to reveal it temporarily.
- **Custom shortcuts**: Change key bindings for Ararat’s commands in Settings › Shortcuts.
- **Chrome extensions**: Install extensions per profile, with their buttons displayed in the address field.

## Installation

Requires a Mac with Apple silicon running macOS 15 or later. Ararat is signed with Developer ID and notarized by Apple.

```sh
brew tap yosukeiida/ararat https://github.com/YosukeIida/ararat
brew install --cask yosukeiida/ararat/ararat
```

If you don’t use Homebrew, download the ZIP from the [latest release](https://github.com/YosukeIida/ararat/releases/latest), unzip it, and move `Ararat.app` to Applications.

### Preview

Install Preview if you want to try changes early. It runs alongside the standard release and keeps its own data and settings separately.

```sh
brew tap yosukeiida/ararat https://github.com/YosukeIida/ararat
brew install --cask yosukeiida/ararat/ararat-preview
```

### Prompts and updates

- During installation, Homebrew asks whether to trust this source (`Do you want to proceed with the trust change? [y/n]`). This prompt appears once each for the standard release and Preview; enter `y` to continue.
- Even when installed through Homebrew, macOS asks for confirmation on first launch. Choose “Open” to continue.
- Updates happen inside the app, and a regular `brew upgrade` won’t update it. To update through Homebrew instead, run `brew upgrade --cask yosukeiida/ararat/ararat` (or end with `ararat-preview` for Preview).

## Migrating from Arc

While Arc is installed on your Mac, open **Settings › General › Import from Arc** to bring your existing setup over. macOS asks for permission before Ararat reads saved passwords.

| Imported | Set up after import |
| --- | --- |
| Spaces (including colors) and profiles | Website sign-ins |
| Favorites, pinned tabs, folders, and Today tabs | Extensions |
| Air Traffic Control rules | Modified keyboard shortcuts |
| Browsing history, saved passwords, and site icons | Archived tabs |

### Arc feature comparison

| Arc feature | Ararat |
| --- | --- |
| Spaces and profiles | Supported |
| Favorites, pinned tabs, and folders | Supported |
| Today tabs and auto-archive | Supported (12 hours by default) |
| Split View | Supported |
| Command Bar | Supported |
| Little Arc | Supported (named Little Window) |
| Peek | Supported |
| Air Traffic Control | Supported |
| Picture in Picture | Supported |
| Space themes | Supported (named Look; up to three colors and grain) |
| Library | Partial (Archive and Downloads) |
| Boosts, Easels, Notes, live folders, and Arc Max | Not supported |

Arc is a product of The Browser Company and is not affiliated with Ararat.

## Sync

Two or more Macs can share spaces, folders, tabs, and the Archive. Everything is end-to-end encrypted on each Mac before syncing, so the sync server cannot read your data. No account is required; pair your Macs with a link and an eight-digit code. Browsing history, cookies, and passwords are not synced.

The default sync server is not open to the public, so using sync requires hosting your own server. See the [sync server README](server/README.md) for setup instructions.

## Security and privacy

> [!WARNING]
> **No warnings for dangerous sites or downloads**
>
> Ararat turns off Google Safe Browsing, which Chrome uses for these warnings. Opening phishing or malware sites will not trigger a warning, downloaded files are not checked against known threat lists, and no download details are sent to Safe Browsing.
>
> macOS still checks downloaded apps when you open them for the first time.

Search suggestions are on by default, which sends what you type in the command bar to your search engine. You can turn this off in Settings › General.

Third-party cookies are blocked by default, and Ararat sends a signal asking sites not to sell or share your data.

## Limitations

There is no built-in ad blocker. If you want one, install an extension.

Spotify does not play yet. Some protected video and music can play, though Ararat lacks the VMP signature that some streaming services require, so other services may not play either.

## Development

Ararat is built with Swift and Rust on top of a patched Chromium. See [Develop Ararat](docs/development.md) for build and test instructions, and [Architecture](docs/architecture.md) for the design.

## Origin of the name

Mount Ararat is where Noah’s ark came to rest, and “ark” is pronounced the same as “Arc”.

## License

Ararat is licensed under [GPL-3.0](LICENSE).
