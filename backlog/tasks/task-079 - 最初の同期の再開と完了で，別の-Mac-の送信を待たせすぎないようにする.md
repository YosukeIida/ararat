---
id: TASK-079
title: 最初の同期の再開と完了で，別の Mac の送信を待たせすぎないようにする
status: Done
assignee: []
created_date: '2026-12-17T13:04:23Z'
updated_date: '2026-12-25T10:37:50Z'
labels: []
dependencies: []
priority: low
ordinal: 85000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-059 の審査で見つかった小さい 2 点（stackmove-review-1.md の Round 2，N5 と N6）．1: 最初の同期の再開時に別の Mac がリースを持つと，最長 30 分待ち，Retry も前面に出すことも効かない（SyncPace.failed）．60 秒を上限にする．2: 最初の同期を終えた Mac が，次の受信までリースを返さず，他の Mac の送信を待たせる．適用の直後に返す．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 最初の同期の再開で，リースの待ちが 1 回 60 秒以内になり，Retry ですぐ試す
- [ ] #2 最初の同期が終わった直後にリースが返される
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 閉じる．原因だった初回公開のリースは，今の同期の方式では使わない（reports/oldsync-1.md の 4）．鍵の交代と重なった時の待ち時間は，この task の対象ではない
<!-- SECTION:NOTES:END -->
