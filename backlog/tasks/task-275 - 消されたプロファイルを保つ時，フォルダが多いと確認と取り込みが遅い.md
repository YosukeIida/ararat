---
id: TASK-275
title: 消されたプロファイルを保つ時，フォルダが多いと確認と取り込みが遅い
status: Done
assignee: []
created_date: '2026-12-27T06:35:56Z'
updated_date: '2026-12-28T15:43:17Z'
labels: []
dependencies: []
priority: low
ordinal: 281000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
フォルダ 1,500 個で，確認が 2.7 秒から 7.0 秒，取り込みが 3.8 秒から 14.9 秒になった．replica/send.rs の initial_folder_size が，フォルダごとに全部の項目を走査する．TASK-242 から分けた
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 フォルダ 1,500 個で，確認が 3 秒以内
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（folder-size-scan，medium）に出した．0.0.15 向け

2026-12-28: 直しが届いた（fa4577310）．フォルダ 1,500 個で確認 0.89→0.71 秒，取り込み 1.46→1.16 秒（release，各 1 回）．前に書いた 7.0 秒と 14.9 秒は debug の値だった見込みで，release では再現しない．走査は 1,577 万→1 万件．0.0.15 の束に入れた

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
