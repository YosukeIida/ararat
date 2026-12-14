# Command bar and overlays plan

`docs/command-overlay-stage2` · 2026-12-14 · [日本語](plan.ja.md) · [Specification](spec.md)

## Summary

Trace which page Return opens, which page receives Find results and which window can undo an archive. [Research](research.md) compares the eleven decisions with the app at `c3b9a7e5`. The [mock](mock/index.html#Home) retains the earlier private crash label and announcement for comparison.

## Technical context

Swift 6 and AppKit present the controls on macOS 15+. Chromium owns live pages and profile services. Rust and SQLite hold the regular workspace. Python and screen-flow generate one offline HTML file. No external service or deployment changes, so no context diagram is needed.

## Project structure

The [model](data-model.md) separates saved selection from pending input and temporary windows. The [contract](contracts/command-overlay.md) covers FR-001 through FR-008. The [quickstart](quickstart.md) exercises SC-001 through SC-003. [gen.py](mock/gen.py) draws both Play and Components using [shared renderers](../mock_components.py) and [Ararat tokens](../mock_tokens.py). A click stands in for a key or timer. Check the 150 ms reveal and 250 ms spinner delay in the app.

## Constitution check

The constitution contains placeholders before and after design. The mock follows [AGENTS.md](../../AGENTS.md) and uses original sample content. The app and database schema stay unchanged.
