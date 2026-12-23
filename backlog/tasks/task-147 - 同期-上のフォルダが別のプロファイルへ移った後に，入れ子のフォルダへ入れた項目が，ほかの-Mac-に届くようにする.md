---
id: TASK-147
title: '同期: 上のフォルダが別のプロファイルへ移った後に，入れ子のフォルダへ入れた項目が，ほかの Mac に届くようにする'
status: To Do
assignee: []
created_date: '2026-12-23T08:28:28Z'
labels: []
dependencies: []
priority: high
ordinal: 153000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 299）．前からある不具合で，乱数の seed 86604 で見つかった．

1. フォルダの中に，入れ子のフォルダがある．
2. A が Arc の再取り込みで，上のフォルダを別のプロファイルの Space へ移す．
3. B が受け取った後，入れ子のフォルダの中へ項目を入れる．
4. B の編集が検証の保留のまま残り，ほかの Mac に届かない．

原因: 画面では入れ子のフォルダを Today へ直して見せるが，共有の記録は前のプロファイルのまま残り，新しい項目の検証が拒まれる．TASK-142 とは別の原因．記録: reports/seed86604/ と reports/syncbusy-review-2-59.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 上のフォルダが別のプロファイルへ移った後，入れ子のフォルダの中への追加と移動が，全部の Mac に同じ内容で届く
- [ ] #2 届く順序を入れ替えても，全部の Mac の内容が一致する
- [ ] #3 既に保留で残っている編集も，更新の後に操作なしで解ける
- [ ] #4 本当に検証に通らない編集は，これまでどおり保留になる
- [ ] #5 86604 の操作の並びを決まった手順の試験にし，直す前の版で失敗する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23 作成．原因は t1vg の途中報告による．方針は最終の報告を見て決める．
<!-- SECTION:NOTES:END -->
