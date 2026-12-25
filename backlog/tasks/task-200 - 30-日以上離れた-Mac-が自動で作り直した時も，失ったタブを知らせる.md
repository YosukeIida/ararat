---
id: TASK-200
title: 30 日以上離れた Mac が自動で作り直した時も，失ったタブを知らせる
status: In Progress
assignee: []
created_date: '2026-12-24T23:48:37Z'
updated_date: '2026-12-25T00:02:50Z'
labels:
  - unit:lost-tab-notices
dependencies:
  - TASK-131
  - TASK-201
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/lost-tab-notices.md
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

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25 owner の決定: B．失ったタブの題名と URL を，今ある知らせと同じ形で Settings の Sync に出し，開き直せるようにする．TASK-159 の残りと同じコードなので，1 つの子に一緒に渡す．TASK-131（知らせ）と TASK-201（作り直し）が同じファイルを変えているので，その後に始める

2026-12-25: 200 と 159 の残りを 1 つの子（Codex）に渡した．土台は 131 と 201 を合わせた版
<!-- SECTION:NOTES:END -->
