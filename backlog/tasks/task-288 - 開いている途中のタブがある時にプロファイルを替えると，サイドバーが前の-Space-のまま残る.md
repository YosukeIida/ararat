---
id: TASK-288
title: 開いている途中のタブがある時にプロファイルを替えると，サイドバーが前の Space のまま残る
status: Done
assignee: []
created_date: '2026-12-27T16:58:28Z'
updated_date: '2026-12-28T00:34:12Z'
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
- [x] #1 足した試験が合格する
- [x] #2 選択を取り消した後の最新の状態が画面に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（profile-switch-stale）に出した．0.0.13 に入れる

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
