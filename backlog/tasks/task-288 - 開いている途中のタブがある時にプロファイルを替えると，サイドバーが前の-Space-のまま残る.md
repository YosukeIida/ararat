---
id: TASK-288
title: 開いている途中のタブがある時にプロファイルを替えると，サイドバーが前の Space のまま残る
status: In Progress
assignee: []
created_date: '2026-12-27T16:58:28Z'
updated_date: '2026-12-27T16:58:33Z'
labels: []
dependencies: []
priority: high
ordinal: 294000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-276 で足した試験 switchingBackRestoresTheDefaultTabWhenItsOpenReplyWasDelayed が毎回落ちて見つかった．EngineAdapter の windowHost(_:showProfile:) は，選択を取り消す処理（invalidateSelection の liveWithdraw）を後から流すため，直前に作った snapshot が古いと判定され，画面に反映されない．ページは新しいプロファイル，サイドバーは前の Space になる．0.0.12 にもある．データは失われない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 足した試験が合格する
- [ ] #2 選択を取り消した後の最新の状態が画面に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（profile-switch-stale）に出した．0.0.13 に入れる
<!-- SECTION:NOTES:END -->
