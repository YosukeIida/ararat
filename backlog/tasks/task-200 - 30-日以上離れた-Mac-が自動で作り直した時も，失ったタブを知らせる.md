---
id: TASK-200
title: 30 日以上離れた Mac が自動で作り直した時も，失ったタブを知らせる
status: Blocked
assignee: []
created_date: '2026-12-24T23:48:37Z'
labels: []
dependencies: []
priority: high
ordinal: 206000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
30 日以上使わなかった Mac は，自動でほかの Mac に合わせる．移した後に送れていなかったタブが消えても，「Unsent edits on this Mac were discarded.」としか出ず，題名も URL も分からない（reset.rs:1054，WorkspaceSync.swift:315）．

owner に聞いていること: A. 今のままか，B. 失ったタブの題名と URL も出し，開き直せるようにする（推奨）か
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 決めたとおりに出る．利用者が確認して捨てた時の表示は変わらない
<!-- AC:END -->
