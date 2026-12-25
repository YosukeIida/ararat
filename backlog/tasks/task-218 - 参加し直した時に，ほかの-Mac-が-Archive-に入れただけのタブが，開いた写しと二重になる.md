---
id: TASK-218
title: 参加し直した時に，ほかの Mac が Archive に入れただけのタブが，開いた写しと二重になる
status: In Progress
assignee: []
created_date: '2026-12-25T11:00:20Z'
updated_date: '2026-12-25T11:39:50Z'
labels:
  - unit:rejoin-leftovers
dependencies:
  - TASK-151
priority: medium
ordinal: 224000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
外された Mac で変えていないタブを，ほかの Mac が Archive に入れただけの場合，参加し直すと，開いた写しが新しい ID で戻り，Archive の分と二重になる．前からある．根拠は reports/review-151.txt の task 1，reports/rejoin-collected-review.txt の (b) の 3
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 外された Mac で変えていないタブは，参加し直すと，ほかの Mac と同じ Archive の 1 件だけになる
- [ ] #2 外された Mac で変えたタブは失われない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 217，218，219 を 1 つの子（Codex，rejoin-leftovers）に渡した

2026-12-25: 実装が完了（rejoin-leftovers，18517d75）．子（Claude）がレビュー中，親が全試験を流している

2026-12-25: レビュー（reports/rejoin-leftovers-review.txt）で統合を止める指摘が 3 件（手動で閉じたペインが消える，分割の幅が失われる，足したペインが別の Space に移る）．どれも分割が絡む．Codex の新しい子（rejoin-leftovers-2）が直している
<!-- SECTION:NOTES:END -->
