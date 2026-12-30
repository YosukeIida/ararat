---
id: TASK-334
title: ararat の repo だけで Homebrew から入れられるようにする
status: In Progress
assignee: []
created_date: '2026-12-30T15:01:42Z'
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
- [ ] #1 Casks/ararat.rb と Casks/ararat-preview.rb が，今の署名，公証，Sparkle の更新に合っている
- [ ] #2 Stable と Preview の公開のたびに，main の cask の版と sha256 が古いまま残らない流れが決まり，docs/architecture.md の 12 節と合う
- [ ] #3 VM で，tap，インストール，起動，更新，削除を確かめた
- [ ] #4 casks-personal から入れた Mac の移し方を確かめた
- [ ] #5 公開の後に，本物の URL で 2 行を確かめた
<!-- AC:END -->
