---
id: TASK-228
title: Space の中の入れ物を入れ替える書き込みを受け付けると，同期が止まり続ける
status: Done
assignee: []
created_date: '2026-12-25T19:30:27Z'
updated_date: '2026-12-25T21:23:06Z'
labels:
  - unit:reorder-keeps-move
dependencies: []
priority: medium
ordinal: 234000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Space の today と pinned の ID を入れ替える書き込みは，今の同期では成功し，その後の同期が毎回「Cannot change entity identity」で失敗する．後から開いたタブも届かない．古い同期は書き込みの時点で断っていた．普通の操作で起きる道は見つかっていない（Arc の再取り込みで ID が変わる場合は未確認）．記録: reports/world-failures.txt
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 書き込みの時点で断り，それまでのデータと同期が変わらない
- [x] #2 Arc の再取り込みで起きるかを確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しと試験の移し替えを子（DeepSeek，reorder-keeps-move）に渡した．直しの試作は data/task214/proposed-fix.patch

2026-12-26: 直しが届いた（reorder-keeps-move，DeepSeek が 1 回で完了）．中継 237 件が合格．子（Claude）がレビュー中．228 は，Arc の再取り込みで入れ物の ID が変わらないことを試験で確かめた

2026-12-26: develop に統合した．製品の操作で断る条件に当たる道は見つからず，Arc の再取り込みでも ID は変わらない
<!-- SECTION:NOTES:END -->
