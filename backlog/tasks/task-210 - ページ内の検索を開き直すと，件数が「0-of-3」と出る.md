---
id: TASK-210
title: ページ内の検索を開き直すと，件数が「0 of 3」と出る
status: Done
assignee: []
created_date: '2026-12-25T00:05:10Z'
updated_date: '2026-12-25T10:06:58Z'
labels:
  - unit:split-peek-border
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/split-peek-border.md
priority: low
ordinal: 216000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
狭い分割で Peek を開いたまま ⌘F を押すと，前の検索語の件数が「0 of 3」と出る．Return を押すと「1 of 3」になる．分割と Peek が無い時に起きるかは未確認．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 開き直した時の件数の表示が，前の検索語の選択と一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 208 と 210 を 1 つの子（Codex）に渡した

2026-12-25: 実装が完了（38499e46）．検証の子が Swift の試験を流している．残りは engine の build と VM

2026-12-25: 検証の子が Swift 222 件を流して合格（38499e46）．残りは engine の build と VM

2026-12-25: macOS 27 の VM で合格（reports/verify-vm-after-preview-3.txt）．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
