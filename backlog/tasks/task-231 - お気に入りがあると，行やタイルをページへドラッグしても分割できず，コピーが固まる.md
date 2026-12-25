---
id: TASK-231
title: お気に入りがあると，行やタイルをページへドラッグしても分割できず，コピーが固まる
status: In Progress
assignee: []
created_date: '2026-12-25T22:09:20Z'
updated_date: '2026-12-25T22:09:24Z'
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
- [ ] #1 お気に入りのタイルと Today の行の両方で，普通の速さのドラッグで分割，並べ替え，フォルダへの移動ができる
- [ ] #2 ドラッグの途中でコピーが残らない．Escape で取り消せる
- [ ] #3 分割がピン留めの画面の外に入った時，見える位置まで動く
<!-- AC:END -->
