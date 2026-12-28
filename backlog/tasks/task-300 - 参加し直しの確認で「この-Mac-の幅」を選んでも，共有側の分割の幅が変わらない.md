---
id: TASK-300
title: 参加し直しの確認で「この Mac の幅」を選んでも，共有側の分割の幅が変わらない
status: In Progress
assignee: []
created_date: '2026-12-28T03:14:40Z'
updated_date: '2026-12-28T03:18:25Z'
labels: []
dependencies: []
priority: low
ordinal: 306000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-290 の直しを読んだ時に見つかった．前からある（c4becb966 でも同じ）．この Mac だけのペインを含む分割で，共有のペインの幅の比が本当に違う時，配置の質問に「この Mac」と答えても，共有側の幅は前のまま（試験で 0.5/0.5 を選んで 0.75/0.25 のまま）．失われる物は無い．答えを反映するか，質問をやめるかを決める
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 答えた配置が共有側に反映される，または質問が出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（medium）に出した．0.0.15 向け
<!-- SECTION:NOTES:END -->
