---
id: TASK-234
title: 時計がずれた Mac が，ほかの Mac のタブを早く，または遅く Archive に入れる
status: In Progress
assignee: []
created_date: '2026-12-25T22:48:30Z'
updated_date: '2026-12-25T22:49:16Z'
labels:
  - unit:activity-clock
dependencies: []
priority: high
ordinal: 240000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の試験の移し替えで見つかった（reports/world-failures-2-final.txt の 4）．preview.1〜3 で起きる．docs/sync-protocol.md:267 は中継の時計で補正した分を記録すると定めるが，今の同期は last_selected を手元の時計のまま送り，自動の Archive の timer も手元の時計で動く（AutoArchive.swift:14）．ずれが Archive までの時間を超えると，表示中のタブが Archive に入ることがある．戻せる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 時計が 2 日進んだ，または遅れた Mac があっても，どの Mac のタブも，正しい時計の時と同じ時に Archive に入る
- [ ] #2 時計が進んだ時に選んだタブの時刻が，時計を直した後に残り続けない
<!-- AC:END -->
