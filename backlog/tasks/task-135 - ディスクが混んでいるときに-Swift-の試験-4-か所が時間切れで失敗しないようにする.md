---
id: TASK-135
title: ディスクが混んでいるときに Swift の試験 4 か所が時間切れで失敗しないようにする
status: Done
assignee: []
created_date: '2026-12-22T21:23:12Z'
updated_date: '2026-12-22T22:11:13Z'
labels: []
dependencies: []
priority: medium
ordinal: 141000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
externalLinksKeepTrustAndOrderAcrossARefusal が 1 回失敗した．原因は，試験の待ちが回数（5 ミリ秒 × 200 回）で打ち切られることで，製品の順序の問題ではない．ディスクの書き込みを重くすると同じ行で再現し，待ちを延ばすと正しい順序で終わった．同じ形の待ちが SplitSwitchTests に 1 か所，HistoryPurgeTests に 2 か所ある．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 4 か所の待ちが，回数でなく時刻の期限で打ち切られる
- [x] #2 ディスクの書き込みの負荷の中で，対象の試験がくり返し成功する
<!-- AC:END -->
