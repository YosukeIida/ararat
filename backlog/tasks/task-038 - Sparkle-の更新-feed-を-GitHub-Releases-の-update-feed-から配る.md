---
id: TASK-038
title: Sparkle の更新 feed を GitHub Releases の update-feed から配る
status: Done
assignee: []
created_date: '2026-12-16T05:54:39Z'
updated_date: '2026-12-16T06:31:11Z'
labels:
  - unit:updatefeed
dependencies: []
ordinal: 44000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
release.sh が feed の URL と公開鍵を bundle-app.sh に渡さず，appcast も公開しないので，配布した app は更新を受け取れない．feed の置き場所は公開 repo の固定 release update-feed（stable.xml，preview.xml）とする（owner の決定，2026-12-16）．envelopes/updatefeed-design-1.md
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 release.sh がチャンネルごとの feed URL と公開鍵を入れて build し，足りなければ build の前に失敗する
- [x] #2 版の release の公開後に署名付き appcast を update-feed に置き，相手のチャンネルの feed を変えない
- [x] #3 update-feed が Latest にも版の tag にもならず，release が無い初回も動く
- [x] #4 feed の手順だけを再実行できる
- [x] #5 --dry-run は GitHub を変えず，feed の手順を表示する
- [x] #6 秘密鍵はファイルのパスで渡し，値を表示せず，Keychain に書かない
- [x] #7 テストと docs の EN/JA を更新し，review で承認される
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
cefbe45a（feat/update-feed）．review-2 で承認．design の VM 検査と merge を待つ．実際の公開は未検証．

cefbe45a を develop に merge した（3103298f）．design の VM 検査（macOS 27.2.1）: valid は build 1000 から 1001 へ更新して再起動し，invalid は署名の不正で ZIP の取得前に拒否した．実物の鍵は check_release_keys を通った．実際の公開で未検証: update-feed が Latest にならないこと，GitHub の転送を経た feed と zip の取得，公証済み app の更新．
<!-- SECTION:NOTES:END -->
