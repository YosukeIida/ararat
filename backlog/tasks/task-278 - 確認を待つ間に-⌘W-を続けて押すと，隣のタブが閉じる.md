---
id: TASK-278
title: 確認を待つ間に ⌘W を続けて押すと，隣のタブが閉じる
status: In Progress
assignee: []
created_date: '2026-12-27T10:23:15Z'
updated_date: '2026-12-27T12:22:11Z'
labels: []
dependencies: []
priority: low
ordinal: 284000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
beforeunload の確認を待つ間に，⌘W を 0.1 秒の間隔でもう 1 回押すと，隣のタブが閉じる．確認で「残る」を選んでも隣は戻らない（Archive か ⇧⌘T で戻せるかは未確認）．0.0.11 では両方のタブが閉じる．記録は data/gate038-hand の 1-twice-new-fast-*
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 確認を待つ間の ⌘W の動きを決め，そのとおりに動く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（close-twice-ntp）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/close-twice-ntp/work，613f34ba）．親が差分を読んだ．0.0.13 向け．残り: Swift，エンジンの build，VM
<!-- SECTION:NOTES:END -->
