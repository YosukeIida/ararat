---
id: TASK-169
title: どのページでも，利用者が選んで WebKit で開き直せるようにする
status: Blocked
assignee: []
created_date: '2026-12-23T23:57:50Z'
updated_date: '2026-12-31T05:35:09Z'
labels: []
dependencies:
  - TASK-168
priority: low
ordinal: 175000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
DRM のサイトだけを WebKit で開く対応の後に，一覧に無いページでも，利用者が選んで WebKit で開き直せるようにする．既定は Chromium のままにする．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 開いているページを WebKit で開き直し，Chromium に戻せる
- [ ] #2 選んだ結果をサイトごとに覚える
- [ ] #3 一覧にある DRM のサイトも，Chromium に戻せる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: owner の提案した順番の 2 段目．TASK-168 を使った結果を見てから，範囲を決める．

2026-12-24: TASK-168 が描画を Chromium のままにする方式に変わった．この task はページごと WebKit で描画する別の仕組みになるので，168 の結果を見て，必要かどうかから決める．

2026-12-24（owner の決定）: ロードマップの一番最後に回す．

2026-12-31: 画面の案だけを webkit-reopen-mock（Claude Opus，medium）に出した．owner が見るまで実装しない

2026-12-31: 画面の案ができた（~/.local/share/ararat-dev/design/webkit-reopen/index.html）．実装はしていない．勧めは，今は作らず，配信サービスの確認で中継では足りないサービスが残った時に作る．作る時の入口は Site controls の「Open with」．owner が見るのを待っている

2026-12-31（owner の決定，t27t の画面で確認）: 保留．今は作らない．実際の配信サービスで中継を試し，足りないサービスが残ったら owner に改めて聞く．画面の案は ~/.local/share/ararat-dev/design/webkit-reopen/ に残す
<!-- SECTION:NOTES:END -->
