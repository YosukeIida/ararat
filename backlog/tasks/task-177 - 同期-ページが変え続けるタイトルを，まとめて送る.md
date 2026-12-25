---
id: TASK-177
title: '同期: ページが変え続けるタイトルを，まとめて送る'
status: Done
assignee: []
created_date: '2026-12-24T03:03:37Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:activity-pacing-held
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/activity-pacing.md
priority: medium
ordinal: 183000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
未読の数やタイマーでタイトルを変え続けるページを開いたままにすると，変わるたびに送る．5 秒に 1 回なら 1 日 17,280 commit，138,240 行の需要になり，グループの 1 日の枠（50,000 行）を 9 時間ほどで使い切る計算（見積もり．実測ではない）．編集は失われないが，枠が減ると同じグループのほかの Mac の編集も届くのが遅くなる．180 秒の試験では，未送信は増え続けず，止めた 3 秒後に最後のタイトルが届いた．根拠: envelope 532，reports/oldsync-stage1-2.md．案: ページが変えたタイトルだけの変更は，ほかの編集と一緒か，長い間隔（例: 5 分）で送る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ページが 5 秒ごとにタイトルを変えても，1 日の行数が枠の 1 割以下に収まる
- [x] #2 変化が止まった後，最後のタイトルがほかの Mac に届く
- [x] #3 利用者が付けた名前と URL の変更は，今と同じ早さで届く
- [x] #4 タイトルだけの変更が残っている間に終了しても，次の起動の後に届く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（535，審査 94．詳細は reports/syncbusy-review-2-94.md の 4）: 直接の原因は，決めてあった規則が v2 に入っていないこと．docs は，閲覧による変更だけが待っている時は 60 秒に 1 回までとしているが，v2 では WorkspaceSync.swift の visitsOnly が常に false で，pace.rs の observe も編集の種類を見ない．
1 台で変わり続けるページが 1 つの時の 1 日の量（計算．枠は 50,000 行）: 5 秒 = 138,240 行（276 %），60 秒 = 11,520 行（23 %），5 分 = 2,304 行（5 %）．AC #1 の 1 割には 60 秒では足りないので，5 分にし，docs の規則も同じ変更で直す．
一緒に直す: 送信中に次の変更が入ると「最初の変更」の時刻が更新されず，次をまとめずにすぐ送る（最悪の条件で commit 10 → 30 回，要求 41 → 95 回．実際の頻度は未計測）．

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
