---
id: TASK-105
title: '同期の作り直しの単位 3: DO の表と確定のトランザクション'
status: Done
assignee: []
created_date: '2026-12-21T05:36:14Z'
updated_date: '2026-12-21T06:49:18Z'
labels: []
dependencies:
  - TASK-103
ordinal: 111000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 3．§1 の保存形式（DO の表）と §2 の確定（枠はメモリ，1 回のトランザクションでの検査と確定，受領記録と書き手の連番）を中継に作る．単位 2 の試験ベクトル（fixtures/sync-v2，server/src/state.ts）の上に乗る．旧経路は単位 14 まで残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 §1 の表が DO の SQLite に作られ，§2 の確定が 1 回のトランザクションで検査と書き込みを行う
- [x] #2 §2 の障害の表の各場合（枠・確定・応答の消失，期限切れ，古い試行，DO の退避）を試験ベクトルで試し，二重確定と取りこぼしが無い
- [x] #3 確定 1 回の書き込みの行数が §6 の固定分（6 行と項目ごとの行）に合うことを手元の workerd で数えている
- [x] #4 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vf の実装ができた（syncdo-1.md）．v2 の表，メモリの枠，1 回のトランザクションの確定と再送．Rust 1,137，Vitest 62，HTTP 17 件が成功．workerd で挿入 3＋更新 1 が 16 行，証明の削除 1 行，枠と再送 0 行．審査は単位 5 の後に t1vd．

2026-12-21: t1vd の審査で受け入れ（syncdo-review-1.md）．should-fix の試験 9 件と @noble/hashes の宣言を足した（審査の mutant 31 件すべて検出）．origin/feat/sync-state-do b900984d（e39e9f34 の上に試験と実装の 2 commit）．orchestrator の確認: 規約，Vitest 71，HTTP 17 件が成功．引き継ぎ: 証明の削除は確定時に課金するので単位 9 で二重に課金しない．受領記録は slot 単位なので単位 11 の交代では新しい slot か受領記録の消去が要る．

2026-12-21: develop に統合（35d3beb4）．
<!-- SECTION:NOTES:END -->
