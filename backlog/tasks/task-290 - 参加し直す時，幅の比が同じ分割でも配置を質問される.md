---
id: TASK-290
title: 参加し直す時，幅の比が同じ分割でも配置を質問される
status: Done
assignee: []
created_date: '2026-12-27T18:06:09Z'
updated_date: '2026-12-28T15:43:17Z'
labels: []
dependencies: []
priority: low
ordinal: 296000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-048 のレビュー（reports/keep-local-review-4-final.txt）で見つかった．この Mac だけのペインを含む分割に，ほかの Mac の幅が反映された後，同じグループに参加し直すと，0.12/0.38 と 1.00/3.00 のように比が同じ幅のどちらを残すかを聞かれる．どちらを答えても結果は同じ．再現の試験: data/keep-local/review4-width-repro.patch
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 比が同じなら質問が出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（sharing-leftovers，medium）に出した

2026-12-28: 直しが届いた（ad5264193＋親の手直し）．core 1,395 合格．0.0.15 の束（batch-015）に入れた．右クリックの待ちは，保存が重い時に 77 ms（最大 161）→ 0.3 ms．残り: Swift，中継，全 VM

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
