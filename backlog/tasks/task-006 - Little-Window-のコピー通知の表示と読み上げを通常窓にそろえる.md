---
id: TASK-006
title: Little Window のコピー通知の表示と読み上げを通常窓にそろえる
status: Done
assignee: []
created_date: '2026-12-13T18:05:06Z'
updated_date: '2026-12-13T18:25:40Z'
labels:
  - unit:lwtoast
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/lwtoast-1.md
ordinal: 12000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 通知の記号，高さと音声が通常窓と異なる．
なぜ: VoiceOver 利用者にコピー完了が伝わらない．
終わり: 通常窓と同じ記号，高さ40 pt，読み上げを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 D-SQ-4 通常窓と同じ記号，高さ40 pt，読み上げを検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
fix/little-window-toast で実装中．

実装とテスト，日英の記述をレビュー中．

D-SQ-4 fix/little-window-toast 178f9d8f を push．extras は screen-little-window+png@windows screen-toasts+png．copy_toast_geometry と copy_toast_announcement と images.copy-toast を確認願います． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
両OSで24件合格．記号，高さ40 pt，読み上げ要求を確認．音声の実聴は未確認（178f9d8f）．
<!-- SECTION:FINAL_SUMMARY:END -->
