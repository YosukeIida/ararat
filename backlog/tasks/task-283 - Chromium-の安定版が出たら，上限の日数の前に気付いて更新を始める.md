---
id: TASK-283
title: Chromium の安定版が出たら，上限の日数の前に気付いて更新を始める
status: To Do
assignee: []
created_date: '2026-12-27T12:41:42Z'
labels: []
dependencies:
  - TASK-282
priority: medium
ordinal: 289000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
159 の安定版が出てから 2 週間以上，更新を始めていなかった（owner の指摘，2026-12-27）．engine/scripts/release-watch はあるが，誰も動かしていない．Chrome は 2 週ごとに版が変わるとの指摘もある
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 新しい安定版と，その中の High と Critical の修正に，1 日以内に気付く
- [ ] #2 気付いた時に，優先度の高い task ができる
<!-- AC:END -->
