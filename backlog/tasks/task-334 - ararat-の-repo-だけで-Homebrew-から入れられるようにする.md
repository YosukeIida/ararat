---
id: TASK-334
title: ararat の repo だけで Homebrew から入れられるようにする
status: Done
assignee: []
created_date: '2026-12-30T15:01:42Z'
updated_date: '2026-12-30T18:28:30Z'
labels: []
dependencies: []
priority: medium
ordinal: 340000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の決定（2026-12-31）: 新しい tap の repo は作らず，この repo を tap にする．書き方は brew tap yosukeiida/ararat https://github.com/YosukeIida/ararat と brew install --cask yosukeiida/ararat/ararat．公開（develop と main への反映，push），casks-personal の変更，導入済みの Mac の切り替えは，owner の了解の後．README は TASK-303
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Casks/ararat.rb と Casks/ararat-preview.rb が，今の署名，公証，Sparkle の更新に合っている
- [x] #2 Stable と Preview の公開のたびに，main の cask の版と sha256 が古いまま残らない流れが決まり，docs/architecture.md の 12 節と合う
- [x] #3 VM で，tap，インストール，起動，更新，削除を確かめた
- [x] #4 casks-personal から入れた Mac の移し方を確かめた
- [x] #5 公開の後に，本物の URL で 2 行を確かめた
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: 準備ができた（branch pstack/brew-tap/work，0b9a14c68．develop にはまだ入れない．owner の公開の了解待ち）．cask は version :latest で，publish-feed.sh が公開のたびに ZIP の写しを固定名（Ararat.zip，Ararat-Preview.zip）で update-feed に置く．公開のたびに main へ commit する必要が無い．代わりに，名指しか --greedy の無い brew upgrade では更新されず，更新は Sparkle が担う．auto_updates は :latest と併用できないので書かない．xattr と zap も書かない．VM（macOS 27.2.1，Homebrew 7.0.24）で 2 行のインストール，起動，更新，削除，Stable と Preview の共存，casks-personal からの移行（同じ 2 行で移れ，保存データは一致）を確認．端末では cask ごとに信頼の確認が 1 回出る（y）．guest は外につながらず，GitHub は guest の server で代用．Sparkle の更新はアプリの置き換えで代用

2026-12-31: 公開の手順の案（親が手元で合流だけ試し，衝突なし）: (1) 公開済みの 0.0.17 と 0.0.22-preview.1 の ZIP を update-feed に固定名で置く，(2) main から短い branch を作り cask と README（TASK-303）だけを入れて main へ，(3) main を develop へ合流，(4) 本物の URL で 2 行を確認，(5) casks-personal の 2 つの cask と bump を外し，tap_migrations.json を置く．Spotify を含む develop を main へ進めなくてよい

2026-12-31: 公開した（main 1e0f79fcd，develop 70d5be49a．update-feed に Ararat.zip と Ararat-Preview.zip）．owner の了解「進めてok」（t27t で本人の入力を確認）．本物の URL で，2 行のまま 0.0.17 と 0.0.22-preview.1 が入る事を，独立した Homebrew の写しで確認（Apple の公証も accepted．起動は VM で確認済み）．残り: casks-personal から 2 つを外す．dotfiles-private の homebrew.nix がその 2 つを宣言しているので，同時に直す必要があり，owner に確認中

2026-12-31: Mac Studio の入手元を切り替えた（dotfiles-private 8a89492，darwin-switch）．source.tap は 2 つとも yosukeiida/ararat，版は 0.0.17 と 0.0.22-preview.1 のまま，保存データ 6,917 file の hash は前後で一致．casks-personal から ararat，ararat-preview，nimbus と bump を外し，tap_migrations.json で移転先を伝える．MacBook Air の適用は未実施（owner の了承に含まれない）
<!-- SECTION:NOTES:END -->
