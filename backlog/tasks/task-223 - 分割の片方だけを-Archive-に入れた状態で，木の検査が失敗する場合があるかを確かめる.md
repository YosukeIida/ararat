---
id: TASK-223
title: 分割の片方だけを Archive に入れた状態で，木の検査が失敗する場合があるかを確かめる
status: In Progress
assignee: []
created_date: '2026-12-25T14:28:28Z'
updated_date: '2026-12-25T14:45:05Z'
labels:
  - unit:rejoin-tree-checks
dependencies: []
priority: medium
ordinal: 229000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 のレビューで，最初の参加の乱数の試験に Archive への移動とタブの移動を加えると，木の検査が 1 度「is cut off at」で失敗した．分割の片方だけを Archive に入れた状態．試験の作り方の問題か，製品の受信の経路でも起きるかは未確認．試験は core/ararat-core/src/sync/replica/ack_test.rs の first_join_after_random_edits_and_answers_match_on_both_macs
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 製品の経路で起きるかを試験で確かめている
- [ ] #2 起きるなら，利用者に見える症状と直し方を書いている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 再現と原因の調査を子（DeepSeek，rejoin-tree-checks）に渡した
<!-- SECTION:NOTES:END -->
