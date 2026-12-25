---
id: TASK-208
title: 狭い分割で Peek を開くと，ペインの枠線が Peek の上に重なる
status: Done
assignee: []
created_date: '2026-12-25T00:05:03Z'
updated_date: '2026-12-25T10:06:57Z'
labels:
  - unit:split-peek-border
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/split-peek-border.md
priority: medium
ordinal: 214000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
選択中のペインの枠線が，Peek のカードの上に出て，アドレスと本文を縦に横切る．明暗とコントラストの 4 通りの全部で起きる（data/afterpreview2-hand の s-*-6-split-peek）．いつからかは未確認．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 分割で Peek を開いた時，枠線が Peek の上に出ない．Peek を閉じると，枠線が今までどおり出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 208 と 210 を 1 つの子（Codex）に渡した

2026-12-25: 実装が完了（38499e46）．検証の子が Swift の試験を流している．残りは engine の build と VM

2026-12-25: 検証の子が Swift 222 件を流して合格（38499e46）．残りは engine の build と VM

2026-12-25: macOS 27 の VM で合格（reports/verify-vm-after-preview-3.txt）．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
