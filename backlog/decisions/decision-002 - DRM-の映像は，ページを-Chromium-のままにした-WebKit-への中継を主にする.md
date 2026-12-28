---
id: decision-002
title: DRM の映像は，ページを Chromium のままにした WebKit への中継を主にする
date: '2026-12-28T21:28:09Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
owner は，DRM が要るサービス全部（Netflix，Disney+，Prime Video など）を，720p に限らず最高の画質で再生したい．ページ全体を WebKit で開く方式は，なるべく避けたい（2026-12-29）．

GPT-6.3 Astra，Fable，Gemini に方式を検討させた．どれもソースと文書を読んだだけで，動かしていない（reports/2026-12-29-drm-video/）．Astra と Gemini は WebKit のページを，Fable は中継を先に勧めた．
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
owner，2026-12-29:

- ページは Chromium のままにし，暗号化された映像と音声の再生だけを WebKit に任せる中継を主にする．Spotify の仕組みを映像に広げる形である．
- 目標は，同じ Mac の Safari と同じ最高画質にする．
- 中継で再生できないか，最高画質が出ないサービスだけ，利用者が自分で選んだ時に WebKit で開く．自動では切り替えない．
- 配信サービスに接続しない試作を 2 つ行う．1 つ目は合成の方法の比較，2 つ目は Ararat のエンジンへの組み込みである．
- 実際のサービスで試す前に，アカウントと規約について owner に改めて聞く．
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
- 試作で 4K か HDR が保てない時，または Chromium の更新の負担が大きすぎると分かった時は，止めて owner に相談する．
- 中継で 4K，HDR，Dolby Vision が画面まで届くかは未確認である．Compass の確認済みの記録は 1080p まで．Ardia には，Chromium のページで Netflix の 4K を再生した統計の記録がある（PR #1963）．
- Ardia は，Safari を名乗って FairPlay を使う機能を，規約と Apple のライセンスを理由に消した（PR #2439）．Compass の開発中には，Disney+ のアカウントが一時的に止められた．同じ危険が残る．
- U-NEXT，ABEMA，DMM TV などの日本のサービスは，渡し方の記録がほとんど無く，1 つずつ確認が要る．
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
- WebKit のページを主にする: 4K の実績があり Chromium の patch も要らないが，拡張機能が使えず，ログインが別になる．予備として残す．
- 映像を Chromium のページの上に重ねる（OpenArch の方法）: 非公開の部品に直接頼り，OpenArch の実装は Dolby Vision を断っている．
- Widevine の認定（VMP 署名）: Netflix と Apple TV は 1080p までで，契約と費用が要る．必要になってから問い合わせる．
<!-- SECTION:ALTERNATIVES:END -->

