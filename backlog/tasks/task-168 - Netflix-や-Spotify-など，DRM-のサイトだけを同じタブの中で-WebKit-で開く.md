---
id: TASK-168
title: Netflix や Spotify など，DRM のサイトだけを同じタブの中で WebKit で開く
status: To Do
assignee: []
created_date: '2026-12-23T23:57:49Z'
labels: []
dependencies: []
priority: medium
ordinal: 174000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Ararat の Chromium には Widevine の VMP 署名が無く，Spotify や Netflix は再生を拒否する見込みが高い．署名には費用と会社が要るため，決めた DRM のサイトだけを WKWebView（FairPlay）で開く．ほかのページは今までどおり Chromium で開く．Preview の公開後に始める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Netflix，Spotify，Disney+ を開くと，同じタブの中で WebKit に切り替わり，ログインしたアカウントで再生できる（owner の実機で確認）
- [ ] #2 一覧に無いサイトは，今までどおり Chromium で開く
- [ ] #3 Google や Apple を経由するログインが，WebKit の中で最後まで終わる
- [ ] #4 Cookie とログインが，Ararat のプロファイルごとに分かれる
- [ ] #5 拡張機能が動かないことと，最初にログインが要ることが，画面で分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: owner が範囲と順番を提案し，design も同じ考え．まず DRM のサイトだけ，その後に全部のページで選べるようにする（次の task）．方式は，タブのページごと WebKit に替える形（Cra，Bay，Ardia と同じ）を前提にする．再生だけを WebKit に任せる Compass の方式は，Chromium 本体へのパッチとサイトごとの調整が多いので，最初は採らない．着手の前に設計で決めること: サイトの一覧，Peek・Little Window・ページ内検索・ダウンロード・権限・自動の休止の扱い．調査: knowledge の oss-arc-like-browsers-drm-playback-methods.md．docs/architecture.md の DRM の項も，そのときに更新する．
<!-- SECTION:NOTES:END -->
