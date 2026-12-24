---
id: TASK-174
title: '同期: 消されたプロファイルの案内に，この Mac での名前を出す'
status: To Do
assignee: []
created_date: '2026-12-24T02:54:57Z'
labels: []
dependencies: []
priority: medium
ordinal: 180000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
消されたプロファイルの確認画面（TASK-163）の文が，自動で付いた名前（Profile 1 など）を総称の「Profile」に丸めて出す．プロファイルが複数ある Mac では，どれを消す案内なのか分からない．案内のとおりに消すと，パスワードなども消えるので，取り違えると戻せない．原因: core/ararat-core/src/sync/initial/review.rs の Catalog::label が，user_renamed でない Profile N と Sync-… を Profile にする．VM（01b3a68c）で確認．実施は Preview の後（ロードマップの段階 2）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 retired_profile の 2 つの文に，Settings → Profiles に出る名前と同じ名前が出る
- [ ] #2 同じ名前のプロファイルが 2 つある時も，どちらかが分かる
<!-- AC:END -->
