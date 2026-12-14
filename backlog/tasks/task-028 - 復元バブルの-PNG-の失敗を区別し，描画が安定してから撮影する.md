---
id: TASK-028
title: 復元バブルの PNG の失敗を区別し，描画が安定してから撮影する
status: Done
assignee: []
created_date: '2026-12-14T06:48:24Z'
updated_date: '2026-12-14T07:08:01Z'
labels:
  - unit:restoreshot
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/restoreshot-1.md
ordinal: 34000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 PNG の復号失敗と不透明画素なしを区別する．判定を緩めずに復元画面を撮影する．
- [x] #2 27 の keyboard-screen-default が3回連続で合格する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-028 test/restore-bubble-settle ce093615 を push 済み（29894c5a 上）．レビュー承認，全1273件・ビルド成功．27 で keyboard-screen-default を3回連続，各回の .out と .err を保存してください． design の確認と統合待ち．

9zzzn の bubble-vm-27-1〜3 で ok，case_ok，exit 0，配置と画像の5条件すべて合格．α=1，初回撮影で363，285，327 ms．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
復元撮影の前に同一窓の不透明度と位置の安定を確認し，PNG 復号失敗を分離．27 で3回連続合格（77ca1cce）．
<!-- SECTION:FINAL_SUMMARY:END -->
