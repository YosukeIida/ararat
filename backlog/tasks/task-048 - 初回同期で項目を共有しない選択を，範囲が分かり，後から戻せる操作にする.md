---
id: TASK-048
title: 初回同期で項目を共有しない選択を，範囲が分かり，後から戻せる操作にする
status: Done
assignee: []
created_date: '2026-12-16T16:08:23Z'
updated_date: '2026-12-28T10:57:46Z'
labels: []
dependencies: []
priority: medium
type: enhancement
ordinal: 54000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
初回同期の確認画面の「Keep Local Only」は，1 つの項目だけに見えて，その記録全体と依存するもの全てを同期から外す．外した後に画面で別の答えを選んでも，外れたままになる（syncfirst-1.md）．TASK-045 では，この操作を競合の行から外すだけにする．core の部分をどうするかは，この task で決める．同期を案内する Stable の条件ではない（syncfirst-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同期から外れるものが，選ぶ前に名前の一覧で示される
- [x] #2 同期を有効にする前なら，選択を取り消して元に戻せる
- [x] #3 使われない core の処理が残っていない
- [x] #4 同期から外した space で新しいタブを開く，共有タブを移す，規則の行き先にする，のどれをしても，その Mac の送信が止まらない
- [x] #5 同期から外したフォルダと分割に新しいタブを作る，共有タブを移す，外したプロファイルに space を作る，のどれをしても，その Mac の送信が止まらない
- [x] #6 この Mac だけの space で開いたタブが，共有の Today に送られない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
space を同期から外すと，その space の新しい記録で送信が止まる．914b528e にもある（syncfirst-review-1.md の 7）．直すまで，space を外す操作を画面に出さない．

フォルダ，分割，プロファイルを外したときも同じように止まることを，t1t4 が core の試験で確かめた（orch-to-design-syncfirst-4.md）．

design が，フォルダと分割もこの task に入れると決めた（syncfirst-design-3.md）．TASK-045 では，大きすぎる記録のうち中に他のものが入るものを外せないようにする．

TASK-041 の報告（syncstall-3.md）では，この Mac だけの space で開いたタブは，共有の Today に置かれて送られる見込みである．その space への道を開く前に直す（syncstall-design-4.md）．

2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 症状は残る．共有しないと決めた Space やフォルダに後からタブを作ると，そのタブは除外されず，親が共有側に無いので保留になる．原因の場所は replica.rs の capture（キーの完全一致だけ）と initial.rs の dependents

2026-12-27: ownerの指示でMediumに上げた（designが選んだ）．0.0.11で同期が使えるようになり，共有しないと決めたSpaceに後からタブを作ると保留になる症状に，利用者が当たりうる．先に#4（送信が止まらない）を直す

2026-12-27 保留: #4 は replica.rs と initial の付近を変える．同じ所を変えた sync-013-review（TASK-141，262，244，241）のレビューが終わってから出す

2026-12-27: Codex（keep-local-sync）に #4〜#6 を出した．0.0.13 向け

2026-12-27: #4〜#6 の直しが届いた（898bb0c0）．レビュー中（keep-local-review）．#1〜#3 は残る（一覧が無い，参加時に個別の取り消しが無い）

2026-12-27: レビューで止める指摘 2 件（共有のタブを除外したタブと分割すると同期から外れる，Swift の試験の時刻の混在）．keep-local-fix（Codex）が直している．前からある問題は TASK-286，TASK-287

2026-12-27: 止める 2 件を直した（87864313，94f11732．core 1,339 合格）．2 回目のレビュー中（keep-local-review-2）

2026-12-28: 2 回目のレビューで止める 1 件（この Mac だけのペインの幅が同期で 50% に戻る．公開済みの版には無い）．286 と 1 つの branch（pstack/rejoin-keep-local/work）にまとめた．指示書は envelopes/pstack/private-pane-width.md．保留: 0.0.12 の VM の全検査（時間を測る項目がある）が終わるまで出さない

2026-12-28: Codex（private-pane-width）に幅とアーカイブの直しを出した．TASK-286 と同じ branch

2026-12-28: 幅，アーカイブ，待ち時間の直しが届いた（4805bcdc．core 1,347 合格）．048 と 286 をまとめてレビュー中（keep-local-review-3）

2026-12-28: 3 回目のレビューで止める 2 件（参加し直すと，この Mac だけのペインと組んだ共有のタブが同期から外れる．Include … Again の選択が確認中に戻る）．rejoin-splits（Codex）が直している．前からの問題は TASK-289

2026-12-28: 止める 2 件を直した（038f9f5a．core 1,356 合格）．直した所だけの最後のレビュー中（keep-local-review-4）

2026-12-28: 最後のレビューは止める指摘なし．大きさの検査の直しも入れ，core の全試験が合格．0.0.14 の束 = pstack/keep-local-review-4/work．残り: Swift と中継の全件，VM

��Done にする前に，受け入れ条件ごとの証拠を確かめる

2026-12-28: 0.0.14（7a9f4e628）で公開済み．条件ごとの証拠: #1 と #2 は最初の確認の画面（SyncReview.swift）で，この Mac だけに残る物が名前の一覧で出て，同期を始める前なら Include … Again で戻せる．始めた後は Settings > Sync の Only on This Mac から戻せる（TASK-287）．中に物が入る大きすぎる記録は外せない（TASK-045）ので，押した結果で隠れて外れる物は無い．#3 は，外す計算（initial.rs の dependents）を参加と送信の両方が使い，使われない code の警告（全 24 件）のうち，この機能の code は 0 件（23 件は試験の sync_stall.rs，1 件は TASK-214 で消す merge.rs の advance_checkpoint）．#4〜#6 は keep_local_test.rs と sync_stall.rs の 6 件（898bb0c0c．直す前はどれも失敗）．限界: 実際の画面で，本番の中継を使った確認はしていない
<!-- SECTION:NOTES:END -->
