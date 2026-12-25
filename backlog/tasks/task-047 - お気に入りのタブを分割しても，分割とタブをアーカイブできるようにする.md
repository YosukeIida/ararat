---
id: TASK-047
title: お気に入りのタブを分割しても，分割とタブをアーカイブできるようにする
status: In Progress
assignee: []
created_date: '2026-12-16T14:42:29Z'
updated_date: '2026-12-25T02:28:09Z'
labels:
  - unit:local-archive-paths
  - unit:favorite-split-archive
dependencies:
  - TASK-194
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/favorite-split-archive.md
type: bug
ordinal: 53000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
お気に入りのタブを分割すると，その分割と中のタブをアーカイブできない（「has no eligible archive path」，edit.rs:1510）．1 台だけでも起き，同期とは関係がない．TASK-043 の分析で見つかった（synctree-1.md の 6 節）．Stable の条件にはしない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 お気に入りのタブを分割した後，分割と中のタブをアーカイブでき，復元もできる
- [ ] #2 今のコードで失敗するテストがある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した
<!-- SECTION:NOTES:END -->
