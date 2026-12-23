---
id: TASK-154
title: Remove test folders after a sync test succeeds
status: To Do
assignee: []
created_date: '2026-12-23T14:48:23Z'
labels: []
dependencies: []
priority: high
ordinal: 160000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The sync tests in cycle_test.rs create .scratch/review-<pid>-<random> for every run and never delete it. Thousands of folders filled the disk on 2026-12-23.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A successful test removes the folder it created
- [ ] #2 A failed test keeps its folder and prints the path
- [ ] #3 Tests that restart in another process still find their data
<!-- AC:END -->
