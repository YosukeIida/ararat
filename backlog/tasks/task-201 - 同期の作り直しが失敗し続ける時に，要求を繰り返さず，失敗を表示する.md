---
id: TASK-201
title: 同期の作り直しが失敗し続ける時に，要求を繰り返さず，失敗を表示する
status: To Do
assignee: []
created_date: '2026-12-24T23:48:39Z'
labels: []
dependencies: []
priority: medium
ordinal: 207000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
タブが約 6,000 を超え，中継が壊れた応答を返し続けると，失敗の文が出ず，毎分 48 回の要求が続く（計算では 1 台で 1 日約 69,000 回）．取り直しを始めた印を DB に残していないため．出どころは TASK-159 の決定 488．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 壊れた応答が続くと，待ちの後に繰り返しが止まり，失敗の文が出る．正しい応答に戻れば，利用者の操作なしか，画面の操作 1 つで再開する
<!-- AC:END -->
