---
id: TASK-264
title: ⌘W の 1 回で，読み込み済みの Today のタブが全部 Archive に移ることがある
status: To Do
assignee: []
created_date: '2026-12-26T21:07:31Z'
labels: []
dependencies: []
priority: high
ordinal: 270000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
161ffc86 の VM（data/gate032-hand/result.md の 2）で，アプリが固まって強制終了した後の 1 回の起動の間に，5 回中 5 回起きた．12 枚が約 10 ミリ秒で移った．読み込んでいないタブは残る．タブは Archive に残る．開き直すと起きず，その後の 14 回，新しい VM の 2 回，preview.5 では起きていない．当時の DB とログは残っていない．Codex（close-all-tabs，astra max）が原因を調べている
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 原因が分かり，⌘W で閉じるのが選択中の 1 つだけになる
<!-- AC:END -->
