---
id: TASK-033
title: Peek の印刷プレビューで Escape の宛先と入力除外の順序を記録する
status: Done
assignee: []
created_date: '2026-12-14T09:11:26Z'
updated_date: '2026-12-14T10:02:37Z'
labels:
  - unit:peekescape
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/peekescape-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/gate007-1.md
ordinal: 39000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 印刷窓への Escape 送信前後にキーと宛先を記録する
- [x] #2 入力が除外された時点との関係を VM で確認する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-033 test/peek-print-escape cf3de134 を push．レビュー承認，直列とビルド合格．両 OS で matrix の screen-peek と c2-screen-peek をお願いします．.err の peek-print-escape before/after と filtered の順を照合します． design の確認と統合待ち．

9zzzz 両 OS 6件ずつ合格．4実行で印刷窓の Escape の送信前後に入力の除外はなく，前の失敗原因は未確定．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
印刷窓の Escape の前後を記録．9zzzz で両 OS 各6件合格．前回の入力除外は再現せず（1e6cb925）．
<!-- SECTION:FINAL_SUMMARY:END -->
