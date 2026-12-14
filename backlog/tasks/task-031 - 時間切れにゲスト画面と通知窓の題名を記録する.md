---
id: TASK-031
title: 時間切れにゲスト画面と通知窓の題名を記録する
status: Done
assignee: []
created_date: '2026-12-14T09:09:28Z'
updated_date: '2026-12-14T09:38:29Z'
labels:
  - unit:timeoutscreen
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/timeoutscreen-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/gate007-1.md
ordinal: 37000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 CheckWindowWait の時間切れにアプリから画面全体を撮り，通知窓の所有者と題名も記録する
- [x] #2 既存の窓の画像と判定を保ち，撮影できない場合も記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-031 test/timeout-screen 3e6b4322 を push．レビュー承認，1,277件とビルド合格．初回のみ .timeout_screen と UNC の .other_windows[].title を記録．profiledelete と c2-close-split をお願いします． design の確認と統合待ち．

9zzzv 両 OS で両アプリが検査開始前に存在し，整理後に c2-close-split と profiledelete の再起動5件が合格．VM では時間切れが再現せず，失敗時の画像回収は未確認．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
初回の時間切れに主画面全体を収録し，通知窓の題名を記録する．9zzzv で両 OS の分割とプロファイル削除は合格．時間切れ時の実画面は未確認（38e2f5fc）．
<!-- SECTION:FINAL_SUMMARY:END -->
