---
id: TASK-138
title: 復旧の切り替え中の終了の後に，前の参加の要求が遅れて成立すると抜けられない問題を直す
status: Done
assignee: []
created_date: '2026-12-23T00:06:26Z'
updated_date: '2026-12-25T10:20:24Z'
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
- [x] #1 4 つが重なった状態から，画面の操作だけで同期に戻れる
- [x] #2 前の候補が参加していない場合の動作は変わらない
- [x] #3 未送信の編集が 1 回だけ届く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（ae275286）．再開の時に，署名済みの名簿と保存済みの要求を照合し，前の要求で参加できていれば，確認の画面から同期に戻る．前の要求で参加した時は，端末の削除は行われない．子（Claude）がレビュー中．中継の試験 recovery_restart_late_add は乱数の後

2026-12-25: レビュー（reports/review-138.txt）で，外すと選んだ Mac がグループに残ったことを画面が伝えないと分かった．知らせを足し，参加だけの復旧の同じ行き止まりも直す．子（Codex）に渡した

2026-12-25: 直した（8d955a4b）．外れなかった Mac を，承認の前と完了の後の Sync の画面で知らせ，OK を押すまで残す．参加だけの復旧を確定し直した時も続けられる．子（Claude）が確かめ直している．中継の試験 recovery_restart_late_add が残り

2026-12-25: 確かめ直し（reports/recheck-138.txt）で，選んだ Mac から参加した別の Mac も残るのに，知らせに出ないと分かった．親が直した（8455cdc9）: 外す対象だった Mac のうち，名簿に残る物を全部知らせる．別の Mac が先に外した物は出さない．承認の前は，まだ押せない Remove… を案内しない文にした．Swift 180 件は直しの前の版で合格．今の版で流し直している
- 残り: 中継の試験 recovery_restart_late_add
- 後で: VoiceOver がこの知らせを自動で読まない．Devices から外した後も，OK を押すまで文が残る
- 知らせが残ったまま 0.0.11-preview.1 に戻すと同期できない（リリースノートの下書き: design/next-notes/task-138-recovery.md）

2026-12-25: 今の版（8455cdc9）の Swift 180 件が合格

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
