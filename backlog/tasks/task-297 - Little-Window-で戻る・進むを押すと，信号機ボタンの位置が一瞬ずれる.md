---
id: TASK-297
title: Little Window で戻る・進むを押すと，信号機ボタンの位置が一瞬ずれる
status: Done
assignee: []
created_date: '2026-12-27T23:02:31Z'
updated_date: '2026-12-28T07:51:26Z'
labels: []
dependencies: []
priority: medium
ordinal: 303000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の報告（2026-12-28，MacBook，0.0.12）: Little Window（x.com）の左上の矢印で戻る・進むと，信号機ボタンの位置が一瞬変わり，窓全体を描き直しているように見える．
コードを読んだ見立て（再現は未確認）: ページの題が変わると AraratBrowserWindow::UpdateTitleBar が窓の題を設定し，AppKit が信号機ボタンを既定の位置（上から約 13 pt）に戻す．Little Window の PopupBarView（LittleWindowBar.swift）は didUpdateNotification などの後追いで 24 pt に直すので，間に 1 コマ以上，既定の位置が描かれうる．主の窓は BrowserWindow.layoutIfNeeded で描く前に直すので起きない．プライベートのポップアップも同じ PopupBarView を使う．今の検査（lights_after_title）は落ち着いた後の位置だけを見るので，見つけられない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 直す前の版で，題が変わる戻る・進むの間に，信号機ボタンが既定の位置で描かれるコマがあることを確かめている．無ければ別の原因を特定している
- [x] #2 戻る，進む，再読み込み，題だけの変更の間，信号機ボタンがどのコマでも動かない．Little Window とプライベートのポップアップの両方で確かめる
- [x] #3 バーの戻る・進む，プロファイル，アドレスも，その間に消えたり動いたりしない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner の体感では，戻る・進むのたびに毎回起きる（x.com，MacBook，0.0.12）．まれな競合ではなく，決まった手順で再現できる見込み

2026-12-28: Codex（little-window-lights，medium）に出した．0.0.14 向け

2026-12-28: 直しが届いた（cf20dab5c）．題の設定の直後に AppKit がボタンを既定の位置へ戻すことを，窓を出さない試験で再現．ボタンの位置を制約で固定した．残り: Swift，VM（screen-window-drag+png，+c2，screen-little-window+png@windows）

2026-12-28: 0.0.14 の束（batch-014）に入れた．Swift 1,665 件合格．残り: VM

2026-12-28: VM 27（gate054）で，題の変更，戻る，進む，再読み込みの間は，描くたびの位置が動かないことを Little Window とプライベートのポップアップで確認．画像も正しい．残り: プライベートのポップアップを開いた直後の最初の記録だけ 11 ポイントずれた（0.138 秒後に 0）．描かれたかは未確認．lights-at-open（Codex medium）が調べている

2026-12-28: VM 27（gate055）で，開いた最初の 1 コマからドラッグまで，Little Window とプライベートのポップアップを 3 回ずつ，描画の方式 2 通りで確認．描かれた位置は全部同じ．前の 11 ポイントは，描く前の配置の途中の値だった（試験で，配置の途中は 8 ずれ，描く時は 0）．残り: 0.0.14 の全検査

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格
<!-- SECTION:NOTES:END -->
