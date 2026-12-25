---
id: TASK-223
title: 分割の片方だけを Archive に入れた状態で，木の検査が失敗する場合があるかを確かめる
status: Done
assignee: []
created_date: '2026-12-25T14:28:28Z'
updated_date: '2026-12-25T16:26:25Z'
labels:
  - unit:rejoin-tree-checks
dependencies: []
priority: medium
ordinal: 229000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 のレビューで，最初の参加の乱数の試験に Archive への移動とタブの移動を加えると，木の検査が 1 度「is cut off at」で失敗した．分割の片方だけを Archive に入れた状態．試験の作り方の問題か，製品の受信の経路でも起きるかは未確認．試験は core/ararat-core/src/sync/replica/ack_test.rs の first_join_after_random_edits_and_answers_match_on_both_macs
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 製品の経路で起きるかを試験で確かめている
- [x] #2 起きるなら，利用者に見える症状と直し方を書いている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 再現と原因の調査を子（DeepSeek，rejoin-tree-checks）に渡した

2026-12-26: 製品の欠陥と分かった（reports/rejoin-tree-checks.txt）．tree.rs の collapse_splits が，分割を消す時に Archive にある残りの子の親を付け替えない．画面と受信の経路では直されるが，保存期限の計算と送信の計画が壊れた木を受け取る．直しを子（DeepSeek，collapse-archived-pane）に渡した

2026-12-26: 直しが届いた（e836aadf，DeepSeek が 1 回で完了．製品は tree.rs だけ）．保存期限の計算に渡るデータが変わるので，子（Claude）がレビュー中．全試験は VM の列が終わってから流す

2026-12-26: レビューは合格（統合を止める指摘は無し．期限，削除の対象，送信，画面は直す前後で一致）．前からある別の問題は TASK-225 に分けた．TASK-224 と合わせた版で全試験を流している

2026-12-26: develop に統合した．合わせた版で Rust 1508，中継 980，単体 157，乱数 1098400 から 40 種が合格．VM は次の全 VM で確認する
<!-- SECTION:NOTES:END -->
