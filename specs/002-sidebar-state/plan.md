# Sidebar states and windows plan

`docs/sidebar-state-stage2` · 2026-12-14 · [日本語](plan.ja.md) · [Specification](spec.md)

## Summary

Verify that revealing the sidebar preserves the page frame, a refused drag preserves order and each window shows only failures for its profile. [Research](research.md) records the three decisions.

## Technical context

The regular macOS 15+ window uses Swift 6, AppKit, Chromium and a Rust workspace backed by SQLite. Python builds [one offline HTML file](mock/index.html#Default) with screen-flow. Clicks advance gestures and timers. No deployment or external system changes require a context diagram.

## Project structure

The [data model](data-model.md) separates saved selections from temporary panels. The [UI contract](contracts/sidebar-state.md) maps FR-001 through FR-008 to controls and failure paths. [gen.py](mock/gen.py) uses [shared values](../mock_tokens.py) and [renderers](../mock_components.py) for Play and Components. The two sidebar mocks share window controls, the URL field, the dock and split rows. Each flow defines its own actions. Run the [quickstart](quickstart.md) to check SC-001 through SC-003.

## Constitution check

Before and after design, the constitution contains only placeholders. Under [AGENTS.md](../../AGENTS.md) this documentation unit uses original drawings and changes no app code or schema.
