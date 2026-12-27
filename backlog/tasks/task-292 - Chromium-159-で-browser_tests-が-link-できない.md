---
id: TASK-292
title: Chromium 159 で browser_tests が link できない
status: To Do
assignee: []
created_date: '2026-12-27T18:59:23Z'
labels: []
dependencies: []
priority: low
ordinal: 298000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-291 の作業で見つかった．skills_geic_browsertest.cc が，未定義の SkillsUpdateObserver::From を参照する．エンジンの browser test を流す時に困る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 browser_tests が build できる
<!-- AC:END -->
