---
id: TASK-286
title: 参加し直した時に，この Mac だけに残すと選んだ物が共有に入る
status: Done
assignee: []
created_date: '2026-12-27T14:30:36Z'
updated_date: '2026-12-28T00:34:12Z'
labels: []
dependencies: []
priority: medium
ordinal: 292000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-048 のレビューで見つかった，前からある問題．creator.rs:288 が除外の記録を消し，確認画面の計算も記録を読まない．既定の選択では，除外したタブと Space が送る側に入った．大きすぎる物は再び聞かれるが，短くなったタブや外へ移したタブは，聞かれずに共有される見込み
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 参加し直しの確認で，前に除外した物が分かり，選び直せる
- [x] #2 聞かれずに共有に入らない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 保留．keep-local-fix（TASK-048）が，同じ除外の記録（sync_local_key）と initial.rs の dependents を書き換えている．その結果の上で直す

2026-12-27: Codex（rejoin-keep-local）に出した

2026-12-28: 直しが届いた（d6d3853e．core 1,341，ffi 216 合格）．親が差分を読んだ．TASK-048 の 2 回目のレビューの後に，まとめて別の系統のレビューに出す

2026-12-28: 幅，アーカイブ，待ち時間の直しが届いた（4805bcdc．core 1,347 合格）．048 と 286 をまとめてレビュー中（keep-local-review-3）

2026-12-28: 3 回目のレビューで止める 2 件（参加し直すと，この Mac だけのペインと組んだ共有のタブが同期から外れる．Include … Again の選択が確認中に戻る）．rejoin-splits（Codex）が直している．前からの問題は TASK-289

2026-12-28: 止める 2 件を直した（038f9f5a．core 1,356 合格）．直した所だけの最後のレビュー中（keep-local-review-4）

2026-12-28: 最後のレビューは止める指摘なし．大きさの検査の直しも入れ，core の全試験が合格．0.0.14 の束 = pstack/keep-local-review-4/work．残り: Swift と中継の全件，VM

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
