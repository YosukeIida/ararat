# Space Looks and Arc import plan

`docs/look-import-onboarding-stage2` · 2026-12-14 · [日本語](plan.ja.md) · [Specification](spec.md)

## Summary

Use the [Look editor](mock/index.html#RowLook) to distinguish a preview from a saved change (FR-001–003). Follow [General](mock/index.html#General) or the [command bar](mock/index.html#Command) through one import, including hidden completion (FR-004–008). [Research](research.md) separates the four verified decisions from the approved confirmation mock.

## Technical context

Swift 6 on macOS 15+ uses SwiftUI in an AppKit popover and AppKit for import. Rust writes the SQLite workspace. Chromium manages browser data. The existing OS services and deployment stay unchanged, so no context diagram is needed.

## Project structure

The [model](data-model.md) separates stored Looks from temporary choices. The [contracts](contracts/flow.md) trace writes, retries and system requests. The [quickstart](quickstart.md) covers SC-001–003.

[gen.py](mock/gen.py) composes screens and sheets from the same drawings. [Shared renderers](../mock_components.py) supply the browser header, window controls, tiles, rows, split, dock and Settings window. [Shared tokens](../mock_tokens.py) supply sidebar and Settings values. The generator reads Look and import values from Swift.

## Constitution check

The constitution still contains placeholders before and after design. Following [AGENTS.md](../../AGENTS.md), the mock uses fictional data and changes no product code or schema.
