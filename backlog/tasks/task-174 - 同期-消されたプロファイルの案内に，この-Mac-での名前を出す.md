---
id: TASK-174
title: '同期: 消されたプロファイルの案内に，この Mac での名前を出す'
status: Done
assignee: []
created_date: '2026-12-24T02:54:57Z'
updated_date: '2026-12-25T10:20:25Z'
labels:
  - unit:profile-notice-name
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/profile-notice-name.md
priority: medium
ordinal: 180000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
消されたプロファイルの確認画面（TASK-163）の文が，自動で付いた名前（Profile 1 など）を総称の「Profile」に丸めて出す．プロファイルが複数ある Mac では，どれを消す案内なのか分からない．案内のとおりに消すと，パスワードなども消えるので，取り違えると戻せない．原因: core/ararat-core/src/sync/initial/review.rs の Catalog::label が，user_renamed でない Profile N と Sync-… を Profile にする．VM（01b3a68c）で確認．実施は Preview の後（ロードマップの段階 2）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 retired_profile の 2 つの文に，Settings → Profiles に出る名前と同じ名前が出る
- [x] #2 同じ名前のプロファイルが 2 つある時も，どちらかが分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装の子（Codex）に渡した．統合は次の Preview の後

実装済み（62afd42b）．親が中継と Swift の試験を流している．統合は Preview の後

62afd42b で中継 3 件，Swift 92 件（1 件ずつ実行）が合格．画面は TASK-195 で見る

親が差分を読み，触った範囲の試験が合格（Rust 20，Swift 191）．レビューの子は使わない．残りは次の Preview の後の統合だけ

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
