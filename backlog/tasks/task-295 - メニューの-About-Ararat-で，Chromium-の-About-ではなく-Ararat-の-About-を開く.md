---
id: TASK-295
title: メニューの About Ararat で，Chromium の About ではなく Ararat の About を開く
status: Done
assignee: []
created_date: '2026-12-27T22:23:02Z'
updated_date: '2026-12-28T07:51:25Z'
labels: []
dependencies: []
priority: medium
ordinal: 301000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の報告（2026-12-28，MacBook，画面の写しあり）: メニューの About Ararat が Chromium の設定のページ（chrome://settings/help）を開く．更新の確認は必ず「An error occurred while checking for updates: 0 (error code 0)」になる．版はエンジンの 158.0.8127.107 だけが出て，Ararat の版が分からない．Get help with Chromium も残る．Ararat の Settings > About（SettingsAbout.swift）には，Ararat の版と Sparkle の更新がある．メニューの項目だけがつながっていない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 メニューの About Ararat が，Ararat の Settings > About を開く．窓が無い時も開く
- [x] #2 Settings > About で，Ararat の版とエンジンの版の両方が分かる
- [x] #3 chrome://settings/help を直接開いた時も，更新のエラーと Chromium のヘルプへのリンクが出ない
- [x] #4 メニューバーの全項目のうち Chromium の画面を開くもの（Delete Browsing Data…，Downloads，Extensions など）を一覧にし，Ararat に同じ役割の画面がある項目はそちらを開く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner がメニューバーの Ararat > About Ararat だと確認（Stable 0.0.12）．main.swift のメニューの組み立ては Settings…（IDC_OPTIONS）だけをつなぎ替えていて，About は Chromium の動作のまま

2026-12-28: Codex（about-menu）に出した．0.0.14 向け

2026-12-28: 直しが届いた（7ce5675e5）．親が差分を読んだ．メニューの全項目の表は docs/menu-bar.ja.md．残り: Swift の全件，エンジンの build（about-page.patch），VM（empty，close，settings-about）．0.0.14 向け

2026-12-28: 0.0.14 の束（batch-014）に入れた．Swift 1,665 件合格．残り: エンジンの build，VM

2026-12-28: VM 27 の対象の項目（gate054，37 件）に合格．残り: 0.0.14 の全検査（27，26.4）

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格
<!-- SECTION:NOTES:END -->
