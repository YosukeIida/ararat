---
id: TASK-335
title: GitHub の CI が，repo の決まりの検査で落ち続けている
status: In Progress
assignee: []
created_date: '2026-12-30T16:45:58Z'
labels: []
dependencies: []
priority: medium
ordinal: 341000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
公開の main と develop の両方で CI が失敗している．Check conventions で止まるので，その後の engine scripts と Rust の試験が流れていない．中身: 日本語訳の無い文書（docs/recovery-retired-exit.md，docs/replica-open-cost.md，docs/reviews/ の 2 つ），WorkspaceSync.swift の syncCredentialDevice，protected-media-renderer-hooks.patch の header．検査の方が古いか，直す物かを 1 つずつ決める
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 develop の CI が最後まで流れて成功する
<!-- AC:END -->
