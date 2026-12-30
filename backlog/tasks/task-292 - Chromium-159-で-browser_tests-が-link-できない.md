---
id: TASK-292
title: Chromium 159 で browser_tests が link できない
status: Done
assignee: []
created_date: '2026-12-27T18:59:23Z'
updated_date: '2026-12-30T09:44:41Z'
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
- [x] #1 browser_tests が build できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: 解けている．エンジンの試験を流す道具（data ではなく design/engine-tests.sh）が，link できない Chromium の試験のファイル（skills_geic_browsertest ほか．docs/architecture.md の一覧）を build の間だけ外して戻す．0.0.21 で browser_tests を build して流した（AraratSessionStorageTest，BrowsingDataModelBrowserTest ほか）
<!-- SECTION:NOTES:END -->
