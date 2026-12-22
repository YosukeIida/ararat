---
id: TASK-132
title: 大きなグループで同じ日に鍵を 2 回交代しても，その日のうちに Mac を外せるようにする
status: In Progress
assignee: []
created_date: '2026-12-22T16:33:53Z'
labels: []
dependencies:
  - TASK-118
priority: high
ordinal: 138000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
中継は交代のたびに 1 日の保護枠から 16,000 行を一律に予約する．交代の後の片付けも同じ枠を使うので，15,000 行のグループでは，同じ UTC の日の交代は 2 回までで，3 回目は 507 になる．除名，フレーズの変更，復旧はどれも交代を使うため，紛失した Mac を翌日まで外せないことがある．実際に使うのは 15,000 行で約 770 行．本番の中継の配備の前に直す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 交代の予約が，freeze で申告した大きさから設計書の式で決まり，上限は 16,000 行のまま．日付をまたいだ予約のし直しも同じ値を使う
- [ ] #2 15,000 行のグループで，片付けが 14,000 行まで使った後でも，同じ日に 3 回以上除名できる
- [ ] #3 100,000 行の付近では今と同じ回数で，どの大きさでも実際の書き込みが予約を超えず，申告を小さくしても枠を越えられない
- [ ] #4 0.0.9 の除名が今までどおり通る
- [ ] #5 日英の設計書に予約の式と，有効な Mac が交代を繰り返してその日のほかの交代を止められることが書かれている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: 原因と実測は syncbusy-review-2-15.md の「507 の原因」，決定は design-to-orch-rotationbudget-220.md．画面の文は TASK-118 の項目 17 と 18 で入れる．片付けの枠を下げる案と，端末ごとの回数の上限は採らない．
<!-- SECTION:NOTES:END -->
