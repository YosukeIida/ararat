---
id: TASK-067
title: 削除されたフォルダの外に表示されたタブの並べ替えが，受信を 2 回挟むと別の Mac の移動に勝つのを直す
status: To Do
assignee: []
created_date: '2026-12-17T04:57:31Z'
labels: []
dependencies: []
priority: low
ordinal: 73000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
共有の親が消えたフォルダのままのタブを並べ替え，送る前に受信が 2 回あり，その間に別の Mac がそのタブを移すと，移した先が失われる．1 回目の受信で，並べ替えが見えている位置への移動として保存されるためである（syncreorder-1.md の「残る制限」）．直すには，並べ替えだけだったことを送信待ちの編集に残す必要がある．タブは失われず，条件が重なる必要があるので，今は直さない（design の決定，order-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この場面で，タブが別の Mac の移した先に残り，両方の Mac が一致する
<!-- AC:END -->
