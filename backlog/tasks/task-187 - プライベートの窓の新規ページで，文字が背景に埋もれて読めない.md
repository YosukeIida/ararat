---
id: TASK-187
title: プライベートの窓の新規ページで，文字が背景に埋もれて読めない
status: To Do
assignee: []
created_date: '2026-12-24T12:26:48Z'
labels: []
dependencies: []
priority: medium
ordinal: 193000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
明るい外観の macOS 27 で，プライベートの窓を開くと，新規ページ（You've gone Incognito）の背景が白く，文字が薄い灰色になり，ほとんど読めない．暗い配色の文字に，暗い背景が付いていない見込み（未確認）．int/after-preview-1 の画面確認で見つけた（2026-12-24）．この版の差分は新規ページに触れていないので前からある見込みだが，以前の版では確かめていない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 明暗の両方の外観で，プライベートの新規ページの文字が読める（コントラスト比 4.5:1 以上）
- [ ] #2 以前の版で起きるかを確認し，原因を記録している
<!-- AC:END -->

## 実装記録

Ararat の `AraratBrowserWindow::AsBrowserView()` は `nullptr` を返す（`engine/ararat/ararat_browser_window.cc:603`）．Chromium は `BrowserView` がある場合にだけタブへウィジェットの色プロバイダを設定する（`browser_window_features.cc:721`，`color_provider_browser_helper.cc:24`）．Ararat では `WebContentsImpl` の既定プロバイダが macOS の外観を参照する（`web_contents_impl.cc:637`，同 1415）．修正前の `ntp_resource_cache.cc:455` はそのプロバイダの `kColorNewTabPageBackground` を `incognito_tab_theme.css:7` に渡していた．`incognito_tab.css:18` の本文色と同 136 のリンク色は明色に固定されており，白背景ではそれぞれ 1.21:1 と 2.11:1 になる．

Incognito 用の CSS を生成する箇所で背景を `#202124` に固定した．明暗とも，本文 `#E8EAED` は 13.36:1，リンク `#8AB4F8` は 7.64:1．Cookie 説明欄の背景 `#282828` では，本文は 12.23:1，リンクは 7.00:1，見出し `#FFFFFF` は 14.74:1．値は sRGB の相対輝度から計算した．反映には engine の再ビルドが必要．

`v0.0.10`，`v0.0.11-preview.1`，修正前の `develop`（`337bd70a`）は Chromium の固定コミット `03768130ff` と同じホスト経路を使う．タグ間で `browser-window-factory.patch` と `AraratBrowserWindow` に差分がなく，修正前の engine patch 履歴に Incognito ページの背景生成や `ColorProviderBrowserHelper` を変更する履歴もない．`v0.0.10` でも同じ条件で起きると判断した．旧版の実機確認は未実施．

`NewTabUIBrowserTest.IncognitoContrastInLightMode` は既定の明色プロバイダで Incognito ページを開き，CSS の計算済みの色からコントラスト比を求める．engine をビルドできる環境で `browser_tests --gtest_filter=NewTabUIBrowserTest.IncognitoContrastInLightMode` を実行する．試験コミット単独では 4.5:1 を下回り，実装コミット適用後は合格する見込み．今回の検証はパッチの適用と色の計算まで．

macOS 27 の VM では，修正版で外観を「ライト」「ダーク」に切り替え，各外観で「新規プライベートウインドウ」を開く．初期ページと新規タブの見出し，本文，リンク，Cookie 説明欄を確認する．通常の窓の新規タブと，プライベートの窓で別のページを開いたときの表示も修正前と比較する．
