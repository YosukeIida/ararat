---
id: TASK-083
title: Clear Archive で，入れ子の Archive のフォルダの記録も消す
status: To Do
assignee: []
created_date: '2026-12-17T16:27:55Z'
labels: []
dependencies: []
priority: low
ordinal: 89000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
スペースを消して Archive に入ったフォルダは，Clear Archive で中のタブが消えた後も，フォルダの記録だけが 2 台に残る．画面の一覧には出ないが，確認の件数には数えられる（finalstack-review-1.md の nit 9．前の版も同じ）．TASK-072 の直し（分割とフォルダをまとめて消す）の後に，まだ起きるかを先に確かめる．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Clear Archive の後に，対象だったフォルダの記録が残らない
- [ ] #2 確認の件数と，消える件数が合う
<!-- AC:END -->
