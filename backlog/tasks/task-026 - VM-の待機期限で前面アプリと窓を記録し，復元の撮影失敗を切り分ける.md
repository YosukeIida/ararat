---
id: TASK-026
title: VM の待機期限で前面アプリと窓を記録し，復元の撮影失敗を切り分ける
status: Done
assignee: []
created_date: '2026-12-14T06:23:32Z'
updated_date: '2026-12-14T07:08:00Z'
labels:
  - unit:gatefocus
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/gate007-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/gatefocus-1.md
ordinal: 32000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 共通の待機診断と close-split，profiledelete，Little Window の期限切れに前面の bundle ID と他プロセスの窓の所有者・layer を記録する．
- [x] #2 復元時の撮影，不透明画素，JSON の失敗を区別し，既存の判定・制限時間・製品の動作を保つ．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
9zzzj の .out は c2-close-split で selected_item が空，profiledelete は Settings 前に key_window が null，復元は撮影経路で nil．原因を記録する検査の差分をレビュー中．

TASK-026 test/gate-focus-diagnostics 29894c5a を push．review 承認，Swift 389＋877，XCTest 3＋1，core と Ararat build 合格．VM は matrix の keyboard-screen-default，c2-close-split，page-only-extension-popup と profiledelete，LW を推奨．9zzzk も引き続き照合します． design の確認と統合待ち．

9zzzl で split，popup，profiledelete 全6件と Little Window 2回が合格．keyboard は no_opaque_pixel．復号失敗を区別する TASK-028 に引き継いだ．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
9zzzl の前面診断と撮影失敗段階を追加．分割，popup，削除，LW は合格．前面喪失の共通原因は未確定（77ca1cce）．
<!-- SECTION:FINAL_SUMMARY:END -->
