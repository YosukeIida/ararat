# Settings plan

`docs/settings-stage2` · 2026-12-14 · [日本語](plan.ja.md) · [Specification](spec.md)

## Summary

Use the [mock](mock/index.html#FirstSpaces) to trace which space, profile or Mac a change affects and what survives Back or Cancel. [Research](research.md) compares the eight decisions with the app at `68143692`.

## Technical context

Swift 6 on macOS 15+ uses AppKit for the window and SwiftUI for panes. Rust stores the regular workspace in SQLite. Chromium manages profile data. The existing relay and Sparkle handle sync and updates. The design changes no deployment or external service, so it needs no context diagram.

## Project structure

The [model](data-model.md) separates stored records from window state. The [contract](contracts/settings.md) traces FR-001 through FR-008 across processes. The [quickstart](quickstart.md) separates offline checks from product tests for SC-001 through SC-003.

[gen.py](mock/gen.py) builds the sheets for Play and Components. It draws the rail, heading, cards and window controls with the [shared renderers](../mock_components.py) and [tokens](../mock_tokens.py). The Settings toolbar has its own history capsule. Browser navigation, splits, dock and toasts belong to other flows.

## Constitution check

The constitution contains placeholders before and after design. The mock follows [AGENTS.md](../../AGENTS.md), uses fictional data and changes neither product code nor schema.
