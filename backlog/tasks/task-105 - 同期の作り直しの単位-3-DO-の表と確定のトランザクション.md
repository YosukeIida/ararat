---
id: TASK-105
title: '同期の作り直しの単位 3: DO の表と確定のトランザクション'
status: In Progress
assignee: []
created_date: '2026-12-21T05:36:14Z'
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
- [ ] #1 §1 の表が DO の SQLite に作られ，§2 の確定が 1 回のトランザクションで検査と書き込みを行う
- [ ] #2 §2 の障害の表の各場合（枠・確定・応答の消失，期限切れ，古い試行，DO の退避）を試験ベクトルで試し，二重確定と取りこぼしが無い
- [ ] #3 確定 1 回の書き込みの行数が §6 の固定分（6 行と項目ごとの行）に合うことを手元の workerd で数えている
- [ ] #4 旧経路の試験がすべて通る
<!-- AC:END -->
