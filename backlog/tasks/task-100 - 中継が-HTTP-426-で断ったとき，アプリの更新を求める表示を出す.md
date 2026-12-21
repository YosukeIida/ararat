---
id: TASK-100
title: 中継が HTTP 426 で断ったとき，アプリの更新を求める表示を出す
status: Done
assignee: []
created_date: '2026-12-20T17:39:58Z'
updated_date: '2026-12-20T17:54:45Z'
labels:
  - sync
dependencies: []
ordinal: 106000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-098 の段階 0（B4）．同期の形を切り替えたグループでは，中継が旧版の経路を HTTP 426 で断る．今の版は 426 を『Relay returned HTTP 426』としか出せないので，切り替えより十分前に，更新を求める表示を配っておく．design の決定（compaction-design-3.md）: 第 2 の更新に入れる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 中継が 426 を返したとき，設定の通常のエラー，操作のエラー，招待の通知で『Sync is paused. Update Ararat to continue.』が出る
- [x] #2 401，403，429，507 とほかの失敗の表示は変わらない
- [x] #3 通常の同期，参加，復旧で 426 を受けたときの表示が試験で確かめられている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
push した（origin/fix/sync-update-on-426 150e57e3，9505107e の上の 2 commit）．審査は可（refuse426-review-1.md）．私の側の試験: 規約，Swift 415+964 件と XCTest 8 件が成功．design の統合を待つ．

design が develop に統合した（4f376dbf，木は 150e57e3 と同じ）．AC は試験と審査（refuse426-review-1.md）で確かめた: 通常の同期，参加，復旧，ペアリングの再開で更新の案内が出る（招待の通知に 426 は届かない），401・403・429・507 は変わらない．origin の branch は消した．worktree refuse426 は t1t4 の席がいるので次の単位で消す．
<!-- SECTION:NOTES:END -->
