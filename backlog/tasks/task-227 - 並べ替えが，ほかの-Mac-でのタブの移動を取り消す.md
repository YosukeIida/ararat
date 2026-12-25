---
id: TASK-227
title: 並べ替えが，ほかの Mac でのタブの移動を取り消す
status: Done
assignee: []
created_date: '2026-12-25T19:30:25Z'
updated_date: '2026-12-25T21:23:06Z'
labels:
  - unit:reorder-keeps-move
dependencies: []
priority: high
ordinal: 233000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Mac B がタブを別の Space へ動かして送る．まだ受信していない Mac A が，同じタブを元の場所で並べ替えて同期すると，両方の Mac でタブが元の Space やフォルダへ戻る．分割から移したタブは Today に出る．タブは消えない．A が先に送った場合は起きない．仕様（docs/sync-protocol.md:78）は，並べ替えだけの編集は共有の親を変えないと定めている．TASK-065 と 067 で直した動作が，今の同期（0.0.11-preview.1 から）の送信に入っていなかった．古い試験を今の同期で動かして見つけた（reports/world-failures.txt，再現は data/task214/task214_repro.rs）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ほかの Mac が動かした先に残る．並べ替えた側の題名などの変更は届く
- [x] #2 分割から出したタブの位置も変わらない
- [x] #3 保留中の編集と，やり直しの送信でも同じ
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しと試験の移し替えを子（DeepSeek，reorder-keeps-move）に渡した．直しの試作は data/task214/proposed-fix.patch

2026-12-26: 直しが届いた（reorder-keeps-move，DeepSeek が 1 回で完了）．中継 237 件が合格．子（Claude）がレビュー中．228 は，Arc の再取り込みで入れ物の ID が変わらないことを試験で確かめた

2026-12-26: develop に統合した．レビュー（reports/reorder-keeps-move-review-final.txt）で 4,506 通りを develop と比べ，2 台が食い違う組の増加は 0．残る点は TASK-230
<!-- SECTION:NOTES:END -->
