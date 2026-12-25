---
id: TASK-138
title: 復旧の切り替え中の終了の後に，前の参加の要求が遅れて成立すると抜けられない問題を直す
status: Review
assignee: []
created_date: '2026-12-23T00:06:26Z'
updated_date: '2026-12-25T01:11:22Z'
labels:
  - unit:recovery-late-join-2
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/recovery-late-join-2.md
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

2026-12-25: 実装が完了（ae275286）．再開の時に，署名済みの名簿と保存済みの要求を照合し，前の要求で参加できていれば，確認の画面から同期に戻る．前の要求で参加した時は，端末の削除は行われない．子（Claude）がレビュー中．中継の試験 recovery_restart_late_add は乱数の後

2026-12-25: レビュー（reports/review-138.txt）で，外すと選んだ Mac がグループに残ったことを画面が伝えないと分かった．知らせを足し，参加だけの復旧の同じ行き止まりも直す．子（Codex）に渡した

2026-12-25: 直した（8d955a4b）．外れなかった Mac を，承認の前と完了の後の Sync の画面で知らせ，OK を押すまで残す．参加だけの復旧を確定し直した時も続けられる．子（Claude）が確かめ直している．中継の試験 recovery_restart_late_add が残り
<!-- SECTION:NOTES:END -->
