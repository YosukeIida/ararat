---
id: TASK-225
title: 送れない編集が待っている時に，片方が Archive の分割のタブを編集すると，開いているタブが全部の Mac で Archive に移る
status: Review
assignee: []
created_date: '2026-12-25T16:03:35Z'
updated_date: '2026-12-25T17:15:23Z'
labels:
  - unit:held-split-edits
dependencies: []
priority: high
ordinal: 231000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある．TASK-223 のレビュー（reports/collapse-archived-pane-review.txt の (b) の 1 と 2）で再現した．大きすぎて送れない編集が待っている間に，片方だけ Archive に入れた分割で次の操作をすると，2 台とも結果が逆になる: 開いている方の改名 → そのタブが Archive に移る．Archive の方の復元 → 復元が取り消される．Archive の方の改名 → 分割へ戻る先を失う．タブは消えない．原因は send/plan.rs の rebase_held が，画面用に分割を畳んだ workspace に編集を当て，修復の結果を送る編集に書き込むこと．同じ理由で，大きい Space の削除を分けて送る時（plan.rs の archive_before_deletion）に「Missing repaired item」で止まる可能性がある（未再現）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 3 つの操作の結果が，保留が無い時と同じになる
- [ ] #2 分けて送る Space の削除が，片方が Archive の分割があっても止まらない
- [ ] #3 ほかの保留中の編集の送信が変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しを子（DeepSeek，held-split-edits）に渡した

2026-12-26: 直しが届いた（dd3c12fb，DeepSeek が 1 回で完了．製品 11 行）．3 つの操作とも保留が無い時と同じ結果になる．「Missing repaired item」は直す前でも再現しなかった．中継の試験 80 件が合格．子（Claude）がレビュー中，親が全試験を流している
<!-- SECTION:NOTES:END -->
