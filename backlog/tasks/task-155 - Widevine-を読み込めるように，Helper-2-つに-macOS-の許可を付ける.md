---
id: TASK-155
title: Widevine を読み込めるように，Helper 2 つに macOS の許可を付ける
status: Done
assignee: []
created_date: '2026-12-23T15:03:59Z'
updated_date: '2026-12-24T23:39:42Z'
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
- [x] #1 Developer ID で署名した bundle の Chromium Helper と Chromium Helper (Aperitif) だけに com.apple.security.cs.disable-library-validation が付き，本体，framework，Renderer，GPU，Alerts の entitlement は変わらない
- [x] #2 test-bundle-app.sh がこの割り当てを確認し，直す前の版で失敗する
- [x] #3 署名した版で，EME の確認のページ（reports/widevine-load-1/eme.html）が KEYS true を示し，公開の Widevine の動画を再生できる（design が VM で確認）
- [x] #4 docs/architecture.md と architecture.ja.md に，許可を付ける理由と影響，VMP は別の課題であることを書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop に統合（01b3a68c，4062292a）．根拠は ~/.config/herdr-agent-team/ararat/reports の widevine-ent-1，syncbusy-review-2-90．VM では署名した版で鍵が通り，デコードも進んだ（design）．映像は実機で見る．

2026-12-24: develop に統合（4062292a）．VM（v13，v14）: 署名した実物の 8 種の Helper を codesign で確認し，割り当ては #1 のとおり（plain と Aperitif だけ disable-library-validation，GPU と Renderer は allow-jit，Alerts と framework は無し）．eme.html は ACCESS ok / KEYS true，公開の Widevine の動画は 851 フレームをデコード（drop 3）．VM の画面には DRM の映像が出ない（Chromium が保護された動画のレイヤーを画面キャプチャと仮想ディスプレイから外す）ので，#3 は実機での映像の確認が残る．

2026-12-25: オーナーが実機（MacBook Air，0.0.11-preview.1）で，Shaka のデモの Widevine の動画を再生できることを確認した．この変更の入っていない 0.0.10 では再生できない
<!-- SECTION:NOTES:END -->
