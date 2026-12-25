---
id: TASK-202
title: 中継が削除の印を隠した時に，参加した Mac の同期が止まらないかを確かめる
status: Done
assignee: []
created_date: '2026-12-24T23:48:40Z'
updated_date: '2026-12-25T11:45:34Z'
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
- [x] #1 止まるかを試験で確かめ，止まるなら画面の操作で抜けられる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（DeepSeek）に渡した

2026-12-25: 止まらない．中継が印を隠しても参加の検証は通るが（印は live のルートに入らない），その後の受信と送信は両方の Mac で続き，消したタブも戻らない．試験 phrase_join_keeps_syncing_after_a_hidden_tombstone を足した．親も流して合格
- 範囲の外: 隠された印の後に鍵を交代する場合は，docs/sync-redesign.md:158 の既知の限界（TASK-143）
- DeepSeek の実績（12 件目，試験）: 1 回で完了．親が出力の行を消した
<!-- SECTION:NOTES:END -->
