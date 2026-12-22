---
id: TASK-136
title: Swift の試験に残る，回数で打ち切る待ちを期限に変える
status: To Do
assignee: []
created_date: '2026-12-22T22:19:46Z'
labels: []
dependencies: []
priority: low
ordinal: 142000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-135 で 4 か所を直した後も，matrixWait（MatrixFixtureTests）など，回数で打ち切る待ちが残っている．closeFromAnotherWindowReachesTheOwningHost が，ディスクが混んでいるときに 1 回失敗した．製品の問題ではないと見ているが，確定していない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 macos/Tests の，条件が成り立つのを待つ所が，どれも時刻の期限で打ち切られる
- [ ] #2 起きないことを一定の時間見る待ちは，長くならない
- [ ] #3 ディスクの書き込みの負荷の中で，Swift の全部の試験が成功する
<!-- AC:END -->
