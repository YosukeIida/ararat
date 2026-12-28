---
id: TASK-299
title: ほかの Mac で消されたタブを，知らずに編集すると，通知なしで消える
status: Done
assignee: []
created_date: '2026-12-28T02:51:04Z'
updated_date: '2026-12-28T15:43:18Z'
labels: []
dependencies:
  - TASK-287
priority: medium
ordinal: 305000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-287 の確認（reports/include-rebase-check-final.txt）で見つかった．前からある．(1) ほかの Mac が消したタブを，それを受け取る前に手元で編集すると，次の同期で手元からも消え，編集も失われ，知らせが出ない．(2) 共有に戻した Space が届く前に，ほかの Mac がそのプロファイルを消すと，Space は手元に残るが，中のタブは知らせなしで Archive に移る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 で，編集した内容が知らせか Archive から取り戻せる，または知らせが出る
- [x] #2 2 で，タブがどこへ移ったかが分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（lost-edit-notice，medium）に出した．0.0.15 向け．受信の動きに触るのでレビューを通す

2026-12-28: 直しが届いた（c9dd80c0f．core 1,393 合格）．消える動きは変えず，知らせに，失われた編集の名前と URL（Open in New Tab つき）と，Archive へ移ったタブの数を出す．親が差分を読んだ．知らせを足すだけで，削除と規約は変わらないので，別のレビューは省く．残り: 中継の試験，Swift，VM

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
