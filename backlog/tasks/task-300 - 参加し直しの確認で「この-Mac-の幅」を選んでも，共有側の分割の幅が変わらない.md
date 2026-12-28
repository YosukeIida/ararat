---
id: TASK-300
title: 参加し直しの確認で「この Mac の幅」を選んでも，共有側の分割の幅が変わらない
status: Done
assignee: []
created_date: '2026-12-28T03:14:40Z'
updated_date: '2026-12-28T15:43:18Z'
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
- [x] #1 答えた配置が共有側に反映される，または質問が出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（medium）に出した．0.0.15 向け

2026-12-28: 答えは前から反映されていた．親の再現は，試験で離脱の前に付けた幅を Replica::install が上書きし，質問が出ない状態を見ていた物だった．調べる中で見つかった別の問題（この Mac だけのペインを除いた幅を，合計が 1 に足りないまま送るので，除いたペインの幅を推定できる）を直した（0b4f706d2．core 1,400 合格）．0.0.15 の束に入れた

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
