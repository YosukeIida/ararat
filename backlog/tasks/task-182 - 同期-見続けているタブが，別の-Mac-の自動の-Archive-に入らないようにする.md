---
id: TASK-182
title: '同期: 見続けているタブが，別の Mac の自動の Archive に入らないようにする'
status: Done
assignee: []
created_date: '2026-12-24T04:08:48Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:activity-pacing-held
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/activity-pacing.md
priority: medium
ordinal: 188000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
B で開いて見続けているタブが，別の Mac の自動の Archive に入り，B のページが閉じる（B で選んでから 13 時間後の時刻で確認）．旧方式は，見ているタブの操作時刻を 5 分ごとに更新して防いでいた．v2 に処理が無い（envelope 549 の 3，553 の B）．Archive から戻せる．Preview の後に直す．送信の回数が増えるので，TASK-177 のまとめ方と一緒に決める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 どれかの Mac で見続けているタブは，ほかの Mac の自動の Archive に入らない
- [x] #2 見続けているだけで増える送信の行数を測り，1 日の枠に対する割合を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（573）: 自動の Archive は，ほかの Mac の直前の復元や操作を受け取る前にも働く．その後にその Mac で Clear すると，ほかの Mac で使っているタブが知らせなしに消え得る．直す時に，この順も試験する（コードの読みではなく，envelope 567 の場面からの推測．未再現）．

2026-12-25: 177 と 182 を 1 つの子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（d5eafc85）．タイトルと閲覧時刻だけの変更は 5 分に 1 回まで（5 秒ごとの変更で 1 日の枠の 4.6%）．見ているタブは 1 時間ごとに時刻を送る（2 台で 0.8%，5 台の分割で 2.4%）．子（Claude）がレビュー中

2026-12-25: Claude Opus のレビューで，統合を止める不具合が 2 件（reports/review-pacing.txt）: 閲覧だけの変更が待つ間，ペアリング，Mac の削除，フレーズの変更が最大 5 分使えない．選んだばかりの古いタブが別の Mac の自動の Archive で閉じる．子（Codex）が直している．Swift 174 件は合格

2026-12-25: 直した（dd24dbc0）．グループの操作は止まらず，古いタブの選択は 3 秒で送る．1 日の行数は変わらない．子（Claude）が同じ再現の試験で確かめ直している

2026-12-25: 再レビューで，前の 3 件は直っていて，統合を止める指摘は無し（reports/recheck-pacing.txt）．Swift 175 件が合格．大きすぎて送れない編集がある時だけ，グループの操作が止まる問題が残るので，続けて直す（envelopes/pstack/activity-pacing-held.md．枠が空いたら始める）．rotation_during_title_changes は中継の試験で確かめる

2026-12-25: 仕上げを子（Codex）に渡した

2026-12-25: 仕上げが完了（activity-pacing-held，d8cb0ef0）．送れない編集がある時も，20 分間の 80 回すべてで同期済みと扱う．親が差分を読み，問題なし．残りは Swift と中継の試験

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
