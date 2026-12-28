---
id: TASK-285
title: 実行ファイルなどのダウンロードの情報を Google に送らない
status: Done
assignee: []
created_date: '2026-12-27T13:30:09Z'
updated_date: '2026-12-28T15:43:17Z'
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
- [x] #1 キーが無い時，ダウンロード，パスワードの再利用，フィッシングの判定の照会を Google に送らない
- [x] #2 ダウンロードが普段どおり終わり，macOS の隔離の印が付く
- [x] #3 手元のサーバーか通信の記録で，送られないことを確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（no-download-pings）に出した．エンジンの build が要るので，Chromium 159 と同じ版に入れる

2026-12-27: 直しが届いた（beef86eb）．キーが無い時は Safe Browsing 全体を無効にする．親が差分を読み，0.0.13 の束に入れた．残り: エンジンの build，ブラウザ試験（KeylessDownloadBrowserTest），VM の通信の記録

2026-12-28: engine-013（b9309247，Chromium 159.0.8154.113）の build と試験が終わった（reports/engine-013-final.txt）．0.0.13 の候補として全試験と全 VM を流している（gate048）

��Done にする前に，受け入れ条件ごとの証拠を確かめる

2026-12-28: #1 の証拠は KeylessDownloadBrowserTest 2 件と DownloadProtectionServiceBrowserTest 6 件の合格（reports/engine-013-final.txt）．#2 の隔離の印と，#3 の通信の記録は，まだ直接の証拠を見ていない

2026-12-28: #2 と #3 を，公開した 0.0.14 と，変更の前の 0.0.12 で VM の通信の記録を比べて確かめている（download-requests，Claude medium）

2026-12-28: VM の通信の記録で，0.0.14 は Safe Browsing への要求 0 件（0.0.12 は同じ操作で sb-ssl.google.com に 3 件＝記録は見落としていない）．隔離の印は付く．#2 は満たさない: dmg と pkg が確認で止まる後退 → TASK-302

2026-12-28: 残りの #2 は TASK-302 の直しで満たす見込み．0.0.15 の全検査に合格したら閉じる

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
