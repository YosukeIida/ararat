---
id: TASK-246
title: 乱数の操作の試験が，利用時刻の食い違いでときどき落ちる
status: In Progress
assignee: []
created_date: '2026-12-26T06:27:10Z'
updated_date: '2026-12-26T06:27:46Z'
labels:
  - unit:activity-real-time
dependencies: []
priority: medium
ordinal: 252000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-143 のレビュー（reports/floor-rotation-review-final.txt の (b)3）で見つかった．last_selected が 2 台で食い違い，develop でも種 2000100〜2000119 の 20 種中 4 種で起きる（1099000〜1099039 の 40 種では起きない）．食い違いの片方は，試験の時計でなく今日の実時刻．製品は keep_open_pages に渡す時刻などに，中継の時刻でなく Mac の実時刻を使う（replica.rs:519，store.rs:1028，edit.rs:1135）．Mac の時計がずれている利用者で，TASK-234 と同じ問題が残っていないかも確かめる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 食い違いを書いた経路が分かっている
- [ ] #2 時計の進んだ Mac で，その経路が未来の時刻を共有しない
- [ ] #3 同じ 20 種が合格する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた
<!-- SECTION:NOTES:END -->
