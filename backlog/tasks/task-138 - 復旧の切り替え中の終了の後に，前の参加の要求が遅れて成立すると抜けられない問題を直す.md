---
id: TASK-138
title: 復旧の切り替え中の終了の後に，前の参加の要求が遅れて成立すると抜けられない問題を直す
status: In Progress
assignee: []
created_date: '2026-12-23T00:06:26Z'
updated_date: '2026-12-25T00:40:43Z'
labels:
  - unit:recovery-late-join
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/recovery-late-join.md
priority: medium
ordinal: 144000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件．参加だけの復旧の応答を失い，端末を外す復旧に切り替える途中で終了し，その後に前の要求が中継で成立すると，再開，取り消し，フレーズのどれでも抜けられない．編集は残る．条件が狭いので Preview は止めない（決定 250）．再現と直す向きは reports/syncbusy-review-2-41.md の 1．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 4 つが重なった状態から，画面の操作だけで同期に戻れる
- [ ] #2 前の候補が参加していない場合の動作は変わらない
- [ ] #3 未送信の編集が 1 回だけ届く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）
<!-- SECTION:NOTES:END -->
