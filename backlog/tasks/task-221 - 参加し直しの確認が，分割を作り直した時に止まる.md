---
id: TASK-221
title: 参加し直しの確認が，分割を作り直した時に止まる
status: In Progress
assignee: []
created_date: '2026-12-25T13:07:33Z'
updated_date: '2026-12-25T14:45:05Z'
labels:
  - unit:rejoin-tree-checks
dependencies: []
priority: medium
ordinal: 227000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある（TASK-218 の最後のレビュー，reports/rejoin-leftovers-final.txt の (b) の 2）．外された Mac で Archive の分割 [a, b] を戻し，ほかの Mac が a と b で新しい分割を作って a を移し，元の Space を消すと，参加の確認が「Invalid record reference or membership clock at author's cut」で止まる．4 通り．画面の操作で抜けられるかは未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この形でも，画面の操作で参加を終えられる
- [ ] #2 手元の編集が失われない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 再現と原因の調査を子（DeepSeek，rejoin-tree-checks）に渡した
<!-- SECTION:NOTES:END -->
