# Page and site actions plan

`docs/page-site-stage2` · 2026-12-14 · [日本語](plan.ja.md) · [Specification](spec.md)

## Summary

Follow the focused document from the URL field to a permission decision or screenshot. Follow a transfer across windows of one profile. [Research](research.md) compares the extension grid at `5d0e5fa8` with the pinned actions at `2a3dc69b`.

## Technical context

The macOS 15+ app uses Swift 6 and AppKit. Chromium owns the page and profile services. Rust and SQLite supply the saved workspace. Python and screen-flow build [one offline mock](mock/index.html#Host). No deployment or external system changes require a context diagram.

## Project structure

Use the [model](data-model.md) to distinguish window selection, document identity and profile history. The [contract](contracts/page-site.md) covers FR-001 through FR-008. [gen.py](mock/gen.py) uses [shared tokens](../mock_tokens.py) and [renderers](../mock_components.py) for the header, split and dock. Play and Components call the same functions. The [quickstart](quickstart.md) covers SC-001 through SC-003.

## Constitution check

The constitution contains only placeholders before and after design. The original illustrations follow [AGENTS.md](../../AGENTS.md). This unit changes no product code or storage.
