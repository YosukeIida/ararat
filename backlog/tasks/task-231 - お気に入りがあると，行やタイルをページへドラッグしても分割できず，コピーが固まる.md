---
id: TASK-231
title: お気に入りがあると，行やタイルをページへドラッグしても分割できず，コピーが固まる
status: Done
assignee: []
created_date: '2026-12-25T22:09:20Z'
updated_date: '2026-12-26T00:18:31Z'
labels:
  - unit:favorite-drag
dependencies: []
priority: high
ordinal: 237000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.4 の候補の VM の確認（reports/verify-vm-gate029-final.txt の TASK-047 の詳細）で見つかった．preview.3 でも同じ．お気に入りが 1 つでもある時，お気に入りのタイルを動かすと，ドラッグ中のコピーがサイドバーに固まり，Escape でもクリックでも消えない．Today の行のドラッグも失敗した．途中の移動の回数を減らした速い操作だけは成功する．自動の操作だけで確かめた．原因（親がコードで確認）: SidebarView の resolveDrag が，お気に入りの上にある間に reloadFavorites を呼び，並びの下見のためにドラッグ元のタイルを画面から外す．macOS はマウスの動きを押し始めた部品に送るので，外すと動きも離した合図も届かない．Today の行で失敗する原因は未確定
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 お気に入りのタイルと Today の行の両方で，普通の速さのドラッグで分割，並べ替え，フォルダへの移動ができる
- [x] #2 ドラッグの途中でコピーが残らない．Escape で取り消せる
- [x] #3 分割がピン留めの画面の外に入った時，見える位置まで動く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しが届いた（pstack/favorite-drag/work，11c800e1 と d0628c62．Swift の全試験 1,574 件が合格．親が差分を読んだ）．原因は，マウスを押した部品を画面から外すと，以後の動きと離した合図が届かないこと．ドラッグの間だけ event monitor 1 つで受ける．preview.4 の候補に入っていないので，**公開の後に統合する**．Today の行の失敗（4-19）は別の原因: 表示中のタブがお気に入りの時，core の make_split が別の一覧どうしの分割を断る（edit.rs:183）．許すか，ページの半分の印を出さないかは owner に聞いている．VM で見る手順は reports/favorite-drag-final.txt

2026-12-26: preview.4 の公開の後，develop に統合した（0805ffe9）．VM の確認中（verify-vm-after-preview-4）

2026-12-26: VM（macOS 27）で合格（reports/verify-vm-after-preview-4-final.txt）．1500〜60 ms の全部の速さで分割，並べ替え，フォルダ，別の Space へ動き，Escape，⌘Tab，⌘H でコピーが残らない．手のマウスでは未確認．次の版に入る
<!-- SECTION:NOTES:END -->
