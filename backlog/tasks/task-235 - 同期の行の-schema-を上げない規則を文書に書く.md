---
id: TASK-235
title: 同期の行の schema を上げない規則を文書に書く
status: In Progress
assignee: []
created_date: '2026-12-25T22:48:32Z'
updated_date: '2026-12-26T05:43:18Z'
labels:
  - unit:schema-rule
dependencies: []
priority: medium
ordinal: 241000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-protocol.md:211-215 は新しい schema の行への編集を保留すると定めるが，今の同期に実装は無い（reports/world-failures-2-final.txt の 1）．schema 2 の行を書く版は無いので，今は起きない．親の決定（2026-12-26）: 同じグループの中では schema を上げない．任意の欄は ext_ で足し，意味の変更は新しい世代で行う
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 日英の仕様書が今の動作と合う
- [ ] #2 ext_ の欄が，古い版の改名，移動，削除で正しく扱われる試験がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（DeepSeek，schema-rule）が始めた
<!-- SECTION:NOTES:END -->
