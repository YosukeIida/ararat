---
id: TASK-054
title: Today に多くのタブがあるときの Clear Today を速くする
status: Done
assignee: []
created_date: '2026-12-16T20:25:47Z'
updated_date: '2026-12-28T01:22:56Z'
labels:
  - unit:clear-today-speed
dependencies:
  - TASK-047
  - TASK-055
ordinal: 60000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Clear Today は，タブが増えると急に遅くなる．同期とは関係なく，同期の修正の前からある．6b42b1a6 に TASK-052 を加えた版で，core の計算だけを測った（release ビルド，ほかのビルドも動いていた）．300 タブで 0.04 秒，1,000 タブで 1.1 秒，3,000 タブで 30 秒．
1 タブごとに全体の検査と一覧の作成を繰り返している（core/ararat-core/src/edit.rs の archive_today と finish_item）ことが原因と，コードから見ている．計測では確かめていない．
同期を案内する Stable の条件にはしない（syncheld-design-2.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 時間のかかっている所が計測で示されている
- [x] #2 3,000 タブの Clear Today が 1 秒未満で終わる
- [x] #3 同じ処理を使う操作（space の削除，フォルダの削除，下のタブのアーカイブ，復元）の時間が報告され，同じ原因なら直っている
- [x] #4 処理の間にウィンドウの操作が止まるかどうかが報告されている
- [x] #5 選択の移り先，取り消し，履歴の結果が修正の前と変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 原因の一部は直っている（全体の検査は 1 回だけ）．残る候補は，1 行ごとの全ウインドウの走査と，次に選ぶタブの線形の探索（edit.rs の archive_today，finish_listed_item）．着手の時に測り直す

2026-12-27: Codex（clear-today-speed）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/clear-today-speed/work，912c52b4）．今の版は直す前から 3,000 タブで 0.2 秒以下で，さらに 0.03 秒以下になった．下のタブのアーカイブは 0.6 秒→0.01 秒．0.0.13 向け．残り: 全試験，VM

��Done にする前に，受け入れ条件ごとの証拠を確かめる

2026-12-28: 証拠は reports/clear-today-speed-final.txt（計測の表，同じ処理を使う操作，直列キューで待つ操作）と全試験，全 VM．0.0.13 で公開した
<!-- SECTION:NOTES:END -->
