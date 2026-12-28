---
id: TASK-302
title: dmg と pkg のダウンロードが「Download failed or blocked」になり，Keep を押すまで保存されない
status: Done
assignee: []
created_date: '2026-12-28T08:31:11Z'
updated_date: '2026-12-28T15:43:18Z'
labels: []
dependencies: []
priority: high
ordinal: 308000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.13 からの後退．TASK-285 で Safe Browsing を無効にした副作用で，Chromium の端末内の規則（危険な種類のファイルは確認を求める）が dmg と pkg に当たる．リンクをクリックしても失敗か遮断と表示され，理由の文が出ない．0.0.12 では確認なしで保存できた．記録: docs/reviews/2026-12-28-download-requests.ja.md
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 利用者がクリックして始めた dmg，pkg，zip のダウンロードが，0.0.12 と同じく確認なしで保存され，隔離の印が付く
- [x] #2 利用者の操作なしで始まった危険な種類のダウンロードは止まり，理由と，残すか捨てるかが画面で分かる
- [x] #3 Google Safe Browsing への要求は 0 件のまま
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（download-keep，medium）に出した．0.0.15 に入れる

2026-12-28: 直しが届いた（d6bb2a7dc）．利用者の操作で始まった物は確認なしで保存し，操作なしの物は「Risky type · Keep or Delete?」と出す．親が差分を読み，0.0.15 の束に入れた．残り: エンジンの build，DownloadTargetDeterminerTest，Swift，VM（dmg，pkg のクリックと，操作なし．Safe Browsing への要求 0 件）

2026-12-28: 0.0.15 の候補（1feadf943，エンジン 4C4C442F…）で Swift 1,672 件合格．VM での確認を download-verify（Claude medium）に出した．DownloadTargetDeterminerTest は試験用プログラムを作り直し中

2026-12-28: VM で確認（クリックと入力の 9 件は確認なしで保存，操作なしの 5 件は停止，Safe Browsing への要求 0 件）．確認の文を 2 行にした（93485e22f）．DownloadTargetDeterminer* を新しい unit_tests で流した: UserGestureOnFirstVisit と TransitionType は合格．落ちた 2 件は製品の問題ではない — ContinueWithoutConfirmation_SaveAs は，利用者が始めた物も初めてのサイトなら確認する古い期待（新しい決定と食い違う．次に patch を触る時に期待を直す），StandardSafeBrowsing_DoesNotSuppress は，試験の中だけで有効にする機能（既定は無効）が前提で，直しの前から落ちる．残り: 全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
