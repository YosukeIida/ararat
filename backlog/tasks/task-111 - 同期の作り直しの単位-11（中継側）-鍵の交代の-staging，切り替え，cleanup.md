---
id: TASK-111
title: '同期の作り直しの単位 11（中継側）: 鍵の交代の staging，切り替え，cleanup'
status: Review
assignee: []
created_date: '2026-12-21T10:57:49Z'
updated_date: '2026-12-21T11:15:45Z'
labels: []
dependencies:
  - TASK-110
ordinal: 117000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 11 のうち中継側．§5 の回転（staging，予約，凍結，一つのトランザクションでの切り替え，旧行の分割回収）と §6 の Rotation and cleanup を中継に作る．単位 9 の中継側（統合済み）の上に乗り，Mac 側（単位 12）を待たない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 staging，予約，凍結，切り替えを一つのトランザクションで行い，最大の入場，予約の使い切り，不確かな確定を試験している
- [ ] #2 交代で removed・retired 世代の最後の位置と受領記録を消し，続く書き手の位置と ACK 行は残す．位置と依存が 512 を超える交代を 400 で拒否する試験がある
- [ ] #3 登録と交代の単位で boundary を [最初の revision, その manifest] で初期化し，交代の直後に alarm を予約する試験がある
- [ ] #4 旧行の分割回収を保護枠 30,000 から引き，証明の日次上限 6,400 と別に数え，両者を足して 1 日 10 万行を超えない試験がある
- [ ] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vf の実装ができた（syncrotate-1.md）．998 チャンクで 10,224 行を計上，切り替えは実測 17 行（端末 1 台）．Vitest 119，HTTP 17 件が成功．接続中のソケットの再認証と本番の課金は未確認．t1vd の審査中．
<!-- SECTION:NOTES:END -->
