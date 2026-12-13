# Sidebar navigation plan

`docs/sidebar-stage2` · 2026-12-14 · [Specification](spec.md) · [日本語](plan.ja.md)

## Summary

In a regular window, check that resizing keeps the focused pane, closing a pin keeps its destination and folding a folder keeps the active row. Use the same drawings for Play and the parts catalogue.

## Technical context

The macOS 15+ desktop app uses Swift 6 tools, AppKit and a Rust workspace backed by SQLite. The Python screen-flow generator emits one offline HTML file. At 164–500 pt, Reload must take at most two clicks (SC-001). No external system or deployment changes, so no context diagram.

## Project structure

[Research](research.md) resolves the layout differences. The [data model](data-model.md) and [UI contract](contracts/sidebar.md) connect workspace edits to visible states. Run the [quickstart](quickstart.md) against [the mock](mock/index.html#Home).

[mock_tokens.py](../mock_tokens.py) reads Swift and `mock-values.json` and defines the shared tokens. [mock_components.py](../mock_components.py) draws rows, tiles and header buttons. [gen.py](mock/gen.py) supplies sidebar states, transitions and component sheets.

For a later app change, use one width rule in `macos/Sources/AraratUI/SidebarDrag.swift` for insertion and all `SidebarView.swift` layout calls. Test partial rows and the 228 pt boundary together.

## Constitution check

Before and after design, the constitution contains only placeholders. Under [AGENTS.md](../../AGENTS.md), this branch starts at develop. The change stays in documentation and mock tooling, uses original symbols and requires no schema or product change.
