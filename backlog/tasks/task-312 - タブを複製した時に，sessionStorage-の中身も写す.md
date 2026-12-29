---
id: TASK-312
title: タブを複製した時に，sessionStorage の中身も写す
status: In Progress
assignee: []
created_date: '2026-12-28T16:07:52Z'
labels: []
dependencies: []
priority: low
ordinal: 318000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-310 から分けた．Chrome の Duplicate は中身の写しを持つ別の領域を作る．Ararat の複製先は休止で始まり，複製元が一度も読み込まれていないと Chromium の kImmediate は空になるので，ディスクの上で写す道が要る（docs/reviews/2026-12-29-session-storage.ja.md，約 170 行）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 複製したタブで，元のタブの sessionStorage が読め，その後の変更は互いに影響しない
<!-- AC:END -->
