---
id: TASK-072
title: 前の送信が終わる前の 2 回目の Clear Archive が失敗しないようにする
status: In Progress
assignee: []
created_date: '2026-12-17T08:34:03Z'
updated_date: '2026-12-17T16:16:16Z'
labels: []
dependencies: []
priority: low
ordinal: 78000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中に，1 回目の Clear Archive の送信が終わる前に 2 回目を確定すると，UNIQUE constraint failed: sync_clear_cursor.only_row で失敗し，何も削除されずに Couldn't save the changes. と出る．何も失われず，送信が終わればできる．Stable の条件ではない（clearhistory-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 1 回目の送信が終わる前でも，2 回目の Clear Archive が成功する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装が終わった（syncfreeze-1.md，snapshot e2acdf9d，席の全試験が通った）．t1t2 が追加の計測と確認を行っている．審査は TASK-063・059・066 の後．

2 回目が終わった（syncfreeze-1.md の Round 2，snapshot 5078d2a6）．071 に別の Mac から届く削除が入った．

審査で必須 2 件（syncfreeze-review-1.md）: 待機中に Archive から戻したタブが後で消える（M3）．Arc の取り込み直しの後，Clear Archive が何も表示せずに効かなくなる（M1）．t1t4 が finalstack で直す．

審査の必須の直しができた（finalstack-1.md の Review of 070 to 073，積み重ね fa919921）．2 回目の審査は finalstack-review-1.md の 5．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

直しの審査で新しい必須 1 件: 64 件を超える Clear Archive で，分割の中のタブが Today に戻る．t1t4 が直す（finalstack-implementation-2-6.md）．

分割のタブが戻る問題を直した（finalstack-1 の 27 と 28）．束の境界 12 通り，入れ子，1 MiB を超える削除を，再起動と 2 台で確かめた（関連 136 件成功）．再審査は A と B の後にまとめて行う．
<!-- SECTION:NOTES:END -->
