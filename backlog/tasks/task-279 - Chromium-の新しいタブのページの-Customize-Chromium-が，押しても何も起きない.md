---
id: TASK-279
title: Chromium の新しいタブのページの Customize Chromium が，押しても何も起きない
status: Done
assignee: []
created_date: '2026-12-27T10:23:16Z'
updated_date: '2026-12-28T00:34:14Z'
labels: []
dependencies: []
priority: low
ordinal: 285000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
chrome://new-tab-page/ を直接開いた時だけ見えるボタン．0.0.12 の候補で確認した（0.0.11 はこのページで落ちる）．Ararat にはサイドパネルが無い．data/gate038-hand の 4-ntp-customize
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ボタンを隠すか，動くようにする
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（close-twice-ntp）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/close-twice-ntp/work，93eafa15）．親が差分を読んだ．0.0.13 向け．残り: Swift，エンジンの build，VM

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
