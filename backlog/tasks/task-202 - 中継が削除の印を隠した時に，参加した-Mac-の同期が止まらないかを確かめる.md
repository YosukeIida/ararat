---
id: TASK-202
title: 中継が削除の印を隠した時に，参加した Mac の同期が止まらないかを確かめる
status: In Progress
assignee: []
created_date: '2026-12-24T23:48:40Z'
updated_date: '2026-12-25T11:31:55Z'
labels:
  - unit:hidden-tombstone-join
dependencies: []
priority: low
ordinal: 208000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
復旧フレーズで参加する Mac に，中継が削除の印の行を隠すと，応答は受け入れられる（設計書が認める限界）．その後に受信と送信が止まるかは未確認．出どころは TASK-159 の決定 470．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 止まるかを試験で確かめ，止まるなら画面の操作で抜けられる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（DeepSeek）に渡した
<!-- SECTION:NOTES:END -->
