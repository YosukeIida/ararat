---
id: TASK-155
title: Widevine を読み込めるように，Helper 2 つに macOS の許可を付ける
status: To Do
assignee: []
created_date: '2026-12-23T15:03:59Z'
labels: []
dependencies: []
priority: high
ordinal: 161000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**次の Preview に入れる**（オーナーの指示，2026-12-24．決定 339）．Developer ID で署名した Ararat では，macOS の library validation が Google 署名の Widevine の読み込みを拒否するので，DRM を使うサイトは Widevine の起動の段階で失敗する（createMediaKeys が CreateCdmFunc not available）．通常の Helper と Helper (Aperitif) に com.apple.security.cs.disable-library-validation を付けた写しでは，公開の Widevine の動画を再生できた（VM，0.0.10）．Arc と Dia も同じ 2 つに付けている．VMP の署名（Spotify，Netflix の再生に要る見込み）はこの task に含めない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Developer ID で署名した bundle の Chromium Helper と Chromium Helper (Aperitif) だけに com.apple.security.cs.disable-library-validation が付き，本体，framework，Renderer，GPU，Alerts の entitlement は変わらない
- [ ] #2 test-bundle-app.sh がこの割り当てを確認し，直す前の版で失敗する
- [ ] #3 署名した版で，EME の確認のページ（reports/widevine-load-1/eme.html）が KEYS true を示し，公開の Widevine の動画を再生できる（design が VM で確認）
- [ ] #4 docs/architecture.md と architecture.ja.md に，許可を付ける理由と影響，VMP は別の課題であることを書く
<!-- AC:END -->
