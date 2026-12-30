---
id: TASK-033
title: Peek の印刷プレビューで Escape の宛先と入力除外の順序を記録する
status: Done
assignee: []
created_date: '2026-12-14T09:11:26Z'
updated_date: '2026-12-30T02:14:39Z'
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

2026-12-30: 0.0.22 の全検査（gate073，26.4）で同じ失敗が再び出て，足した記録で原因が分かった．印刷の画面が最初に描画されるまで，Chromium はキーを捨てる（render_input_router.cc の FilterInputEvent，reason=inactive）．検査が描画を待たずに Esc を 1 回だけ送っていた．検査を，入力を受け付けるまで待つ形に直した（13a20e85c）．製品の問題ではない
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
印刷窓の Escape の前後を記録．9zzzz で両 OS 各6件合格．前回の入力除外は再現せず（1e6cb925）．
<!-- SECTION:FINAL_SUMMARY:END -->
