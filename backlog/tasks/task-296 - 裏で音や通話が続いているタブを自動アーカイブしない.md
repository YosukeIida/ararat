---
id: TASK-296
title: 裏で音や通話が続いているタブを自動アーカイブしない
status: Done
assignee: []
created_date: '2026-12-27T22:59:59Z'
updated_date: '2026-12-28T07:51:25Z'
labels: []
dependencies: []
priority: medium
ordinal: 302000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-064 の決定の実装．使用中とみなすのは，音を再生しているタブと，マイク，カメラ，画面共有を使っているタブ（相手が黙っている通話も含む）．Ararat でミュートしたタブは，通話中でなければ守らない．使用中の間は TASK-182 と同じ仕組みで利用時刻を更新し，別の Mac の自動アーカイブからも守る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 期限を過ぎても，音の再生中または通話中のタブは自動アーカイブされず，ページも閉じない
- [x] #2 再生や通話が終わると，その時から設定の時間が過ぎた後に自動アーカイブされる
- [x] #3 同期中の別の Mac でも，使用中のタブは自動の Archive に入らない
- [x] #4 使用中のタブで増える送信の行数を測り，1 日の枠に対する割合を記録している
- [x] #5 明示して閉じる操作，Clear Today，削除の動きは変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（keep-playing-tabs，medium）に出した．0.0.14 向け

2026-12-28: 直しが届いた（f2be15be7．core 1,365，ffi 217 合格）．親が差分を読んだ．同期の追加は，1 タブが 24 時間続いた時に 192 行（1 日の枠 50,000 行の 0.384%），止まった時に 8 行．残り: Swift，中継，エンジンの build，VM

2026-12-28: VM 27 の対象の項目（gate054，37 件）に合格．残り: 0.0.14 の全検査（27，26.4）

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格
<!-- SECTION:NOTES:END -->
