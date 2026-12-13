---
id: TASK-010
title: Passwords の戻る操作とタイトルを統一する
status: Done
assignee: []
created_date: '2026-12-13T18:05:07Z'
updated_date: '2026-12-13T20:07:19Z'
labels:
  - unit:passwordspane
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/passwordspane-1.md
ordinal: 16000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 詳細と追加から一覧に戻れず見出しもほかと異なる．
なぜ: 設定の移動方法が一貫しない．
終わり: 詳細と追加から戻れ，アイコンとスクロール時タイトルが一致する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 E-SQ-5/8 詳細と追加から戻れ，アイコンとスクロール時タイトルが一致する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
fix/passwords-pane で実装中．

実装とテスト，日英の記述をレビュー中．

fix/passwords-pane b5cedac6 承認済み．開発用検査版で screen-settings-passwords+png．conditions.detail で表示確認，伏せ字に戻してから撮影．構造規則の修正前2件失敗，修正後全10件成功．vm-checks 日英追記． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
9zzx は両 OS 各23件合格．模擬認証で詳細の伏せ字，破棄の確認と編集継続，一覧への復帰，見出しの切替を確認（b72fdb8e）．
<!-- SECTION:FINAL_SUMMARY:END -->
