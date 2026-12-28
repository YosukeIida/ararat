---
id: TASK-310
title: タブを復元しても，サイトの sessionStorage がつながらない
status: In Progress
assignee: []
created_date: '2026-12-28T15:49:34Z'
updated_date: '2026-12-28T16:03:04Z'
labels: []
dependencies: []
priority: low
ordinal: 316000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-307 のレビュー（reports/session-cookies-review-final.txt）から．前からある．Ararat のタブの復元は，前の保存の領域（session storage namespace）につなぎ直さないので，sessionStorage に状態やログインを持つサイトは，開き直した後に続かない．Chrome の復元ではつながる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Restore windows and tabs で開き直したタブで，sessionStorage が前のまま読める
- [ ] #2 別のタブと混ざらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（session-storage，medium）に出した．0.0.16 には入れない
<!-- SECTION:NOTES:END -->
