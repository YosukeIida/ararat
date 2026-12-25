---
id: TASK-203
title: 同じリンクの規則がある時に，参加の確認で「このMac」を選ぶと止まる
status: Review
assignee: []
created_date: '2026-12-24T23:48:42Z'
updated_date: '2026-12-25T00:41:47Z'
labels:
  - unit:join-same-rule
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/join-same-rule.md
priority: low
ordinal: 209000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
グループと手元に同じ行き先の規則があり，持ち主のプロファイルだけが違うと起きる．「共有」を選べば参加できる．試験は DB に直接書いて起こしており，画面の操作で起きるかは未確認（initial.rs:661）．直しの案は reports/syncbusy-review-2-87/suggest.patch．出どころは TASK-159 の決定 491．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 どちらを選んでも参加できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（OpenCode Go の DeepSeek V4.1 Flash 1214 max）に渡した．owner の指示で，難しくない実装をこのモデルに任せる最初の 1 件

2026-12-25: 実装が完了（bfbb590c．製品は 1 か所）．所要は約 14 分．新しい試験を含む 138 件が合格．画面では，同期する前の Mac で Arc を取り込み直した時に起こり得る．親が差分を読み，問題なし．別の子（Claude）が確かめている
<!-- SECTION:NOTES:END -->
