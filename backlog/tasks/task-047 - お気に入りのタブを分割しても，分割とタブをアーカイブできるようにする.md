---
id: TASK-047
title: お気に入りのタブを分割しても，分割とタブをアーカイブできるようにする
status: In Progress
assignee: []
created_date: '2026-12-16T14:42:29Z'
updated_date: '2026-12-25T20:31:36Z'
labels:
  - unit:favorite-split-pinned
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

2026-12-25: 今の版でも起きる（試験 4a6adea4，pstack/favorite-split-archive/work）．原因: 分割はお気に入りの下にそのまま作られるが，お気に入りに置けるのはタブだけなので，Archive に入れる時に止まる．**分割の置き場所を owner に聞いている**: A Today（起動し直した時の修復と同じ．自動の Archive の対象になる），B 同じ Space のピン留め（保存したタブとして残る．親の推奨），C お気に入りのまま（同期の決まりと表示も変える）

2026-12-26: owner の決定: B．分割は同じ Space のピン留めに置く（位置は最後．親の決定）．直しを子（DeepSeek，favorite-split-pinned）に渡した
<!-- SECTION:NOTES:END -->
