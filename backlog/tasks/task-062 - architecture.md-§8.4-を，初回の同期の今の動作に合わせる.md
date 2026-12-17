---
id: TASK-062
title: architecture.md §8.4 を，初回の同期の今の動作に合わせる
status: To Do
assignee: []
created_date: '2026-12-17T03:27:34Z'
labels: []
dependencies: []
priority: low
ordinal: 68000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/architecture.md と .ja.md の §8.4 が，TASK-045 の後のコードと 2 か所で違う．sync-protocol.md の 189 行と 191 行が正しい．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 §8.4 が，スペースの対応付けは ID の一致と，空の Space の自動の対応付けだけだと日英で述べる
- [ ] #2 §8.4 が，端末だけに残せるのは分割の外のタブ，規則，設定だけだと日英で述べる
<!-- AC:END -->
