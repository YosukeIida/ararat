---
id: TASK-309
title: 大きすぎる分割の一覧に，中のタブの活動時刻が「Workspace change」として余分に並ぶ
status: In Progress
assignee: []
created_date: '2026-12-28T15:41:15Z'
updated_date: '2026-12-28T16:03:04Z'
labels: []
dependencies: []
priority: low
ordinal: 315000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 のレビュー（reports/old-log-final-review-final.txt）から．前からある．大きすぎる Split を確認の画面で外す時，3 件のほかに活動時刻の 2 件が Workspace change と出て，利用者には意味が分からない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 大きすぎる分割の一覧に，利用者が知っている物の名前だけが出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（oversized-names，medium）に出した．0.0.16 には入れない
<!-- SECTION:NOTES:END -->
