---
id: TASK-285
title: 実行ファイルなどのダウンロードの情報を Google に送らない
status: In Progress
assignee: []
created_date: '2026-12-27T13:30:09Z'
updated_date: '2026-12-27T13:52:49Z'
labels: []
dependencies: []
priority: high
ordinal: 291000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-171 の調査で見つかった．キーが無いのに Safe Browsing の設定が有効なため，対象の種類のファイルをダウンロードすると，ファイルの URL，参照元，ハッシュ，ファイル名を sb-ssl.google.com に送る作りになっている（check_client_download_request_base.cc，download_protection_delegate_desktop.cc）．Google はキーの無い要求を断る見込みで，利用者は守られない．コードで確認した．実際の通信は未確認．公開済みの版にもある
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 キーが無い時，ダウンロード，パスワードの再利用，フィッシングの判定の照会を Google に送らない
- [ ] #2 ダウンロードが普段どおり終わり，macOS の隔離の印が付く
- [ ] #3 手元のサーバーか通信の記録で，送られないことを確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（no-download-pings）に出した．エンジンの build が要るので，Chromium 159 と同じ版に入れる

2026-12-27: 直しが届いた（beef86eb）．キーが無い時は Safe Browsing 全体を無効にする．親が差分を読み，0.0.13 の束に入れた．残り: エンジンの build，ブラウザ試験（KeylessDownloadBrowserTest），VM の通信の記録
<!-- SECTION:NOTES:END -->
