---
id: TASK-166
title: '同期: 同期の作り直しの途中で，別の Mac の編集と通信の切断が重なっても，再開できるようにする'
status: Done
assignee: []
created_date: '2026-12-23T21:27:23Z'
updated_date: '2026-12-24T02:07:08Z'
labels: []
dependencies: []
priority: high
ordinal: 172000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 423，430）．31 日以上離れていた Mac が同期を作り直す時，状態の先頭を読んだ後に別の Mac が編集し，1 ページ目を受け取った後に通信が切れると，以後は Proof gap で止まり続ける．別の Mac がもう一度編集すると再開する．原因: core/ararat-core/src/sync/replica/reset.rs の read_current が，途中で先頭が変わった後のページを保存し，次の回に使う．記録: envelopes/orch-to-design-429.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 取得の途中の編集と切断が，どのページの前後で重なっても，次の同期で再開する．アプリを再起動しても同じ
- [x] #2 編集の無い切断では，受け取り済みのページを使って途中から続く
- [x] #3 普通の受信でも，同じ出来事で止まらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の resetpages-1，syncbusy-review-2-83．

2026-12-24: 前に失敗した 5 種を 10 回ずつ繰り返し，50 回とも成功（stack-26）．
<!-- SECTION:NOTES:END -->
