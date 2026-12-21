---
id: TASK-111
title: '同期の作り直しの単位 11（中継側）: 鍵の交代の staging，切り替え，cleanup'
status: Done
assignee: []
created_date: '2026-12-21T10:57:49Z'
updated_date: '2026-12-21T12:31:08Z'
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
- [x] #1 staging，予約，凍結，切り替えを一つのトランザクションで行い，最大の入場，予約の使い切り，不確かな確定を試験している
- [x] #2 交代で removed・retired 世代の最後の位置と受領記録を消し，続く書き手の位置と ACK 行は残す．位置と依存が 512 を超える交代を 400 で拒否する試験がある
- [x] #3 登録と交代の単位で boundary を [最初の revision, その manifest] で初期化し，交代の直後に alarm を予約する試験がある
- [x] #4 旧行の分割回収を保護枠 30,000 から引き，証明の日次上限 6,400 と別に数え，両者を足して 1 日 10 万行を超えない試験がある
- [x] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vf の実装ができた（syncrotate-1.md）．998 チャンクで 10,224 行を計上，切り替えは実測 17 行（端末 1 台）．Vitest 119，HTTP 17 件が成功．接続中のソケットの再認証と本番の課金は未確認．t1vd の審査中．

2026-12-21: 審査で差し戻し（syncrotate-review-1.md）．must-fix は試験だけ 2 件（512 の上限と交代直後の alarm の試験が効いていない）．実装の誤りは無し．行数（10,224）は再現．should-fix 6 件（入場の上限と容量の試験，旧 epoch の証明の回収で計数が負になりうる件，試行の上限ほか）も t1vf が修正中．ソケットの再認可は WebSocket の受付経路を足す単位へ引き継ぎ．

2026-12-21: t1vf の再修正ができた（syncrotate-2.md）．S-2 の旧 epoch の証明の回収で計数が −1 になり 100,001 件目を受理することを再現して直した．対象の mutant 29 件をすべて検出．8 台の除名を伴う復旧の切り替えは 54 行．Vitest 131，HTTP 17 件が成功．t1vd の再審査待ち（単位 7 の後）．

2026-12-21: 再審査 2 で受理（syncrotate-review-2.md）．origin/feat/sync-state-rotate 2824fb03（develop faeeeeb2 の上に試験 c9dbfc5f，実装 9455778c，§5 の docs 2824fb03）．orchestrator の確認: 規約，Vitest 131 件，HTTP 試験が成功．S-2 は実装の誤りではなく C1 の mutant での振る舞いだった．引き継ぎ: 単位 12 は 3 回目の 409 でリースの残りを確かめる，単位 8 は切り替えの行数を billed row counters で確かめる，WebSocket の受付経路の単位はソケットの再認可．

2026-12-21: 単位 9a の節（52fc11dd）と docs で衝突したので，develop b18b8507 の上に作り直して origin/feat/sync-state-rotate-2 2ee71f42 に push（force push を避けて新しい branch 名）．server は 2824fb03 と同一．

2026-12-21: develop に統合（abacf940）．
<!-- SECTION:NOTES:END -->
