---
id: TASK-237
title: 未送信の移動が重なる時の，残る小さい点
status: Done
assignee: []
created_date: '2026-12-26T01:11:05Z'
updated_date: '2026-12-26T02:34:28Z'
labels:
  - unit:pending-moves
dependencies: []
priority: medium
ordinal: 243000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-230 と TASK-233 のレビュー（reports/reorder-cycle-review-final.txt の (b)）で見つかった．1. 未送信の移動が 2 つあり，相手の移動と輪を作ると，受信の後に見えた形が，送った後に変わる（再現は data/task214/review-233-two-unsent.rs．前からある）．2. 動かして戻した編集で，間に Archive の消去を挟んだ時と，まとめ送りで大きい取り込みを挟んだ時に，相手の移動が失われる．3. フォルダの削除が保留の間，自分の並びが残らず，相手がそこへ移したタブが自分の画面で Archive に見える．4. 動かして戻した編集があると，未送信の個別の編集が 1,000 件で最初の送信が 0.4 秒から 2.7 秒，3,000 件で 7.3 秒から 13.1 秒になる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 の再現の試験が通り，移動だけの乱数で，受信の後に見えた形が送った後も変わらない
- [x] #2 2 の 2 つの場面で相手の移動が残る
- [x] #3 4 の 1,000 件と 3,000 件が，直す前（0.4 秒，7.3 秒）と同じ程度に戻る
- [x] #4 3 の扱いが決まり，直すか，理由が記録されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子が 150 行の上限で一度止まった．親の決定: 上限は製品のコードだけ．対象は輪，動かして戻した編集，保留中のフォルダの削除．対象外で前からある物: 未送信の改名だけがある項目では，相手の移動が，自分が送るまで画面に出ない（merge.rs の materialization_of が，未送信の行をまるごと反映の対象から外すため）

2026-12-26: 直しが届いた（pending-moves，cea37426 まで 6 commit）．最初の送信は 1,000 件で 7.3 秒から 0.4 秒，3,000 件で 9.6 秒から 1.1 秒．乱数 1,537 通りで消失，食い違い，停止は 0．Claude がレビュー中

2026-12-26: develop に統合した．レビューで見つかった 1 件（消したフォルダや分割を，送信前に Arc の取り込みで戻すと，中身が外れる）は親が直し，試験 tests/sync_reimport.rs を足した．残る点は TASK-238．中継の全試験は 234 の木で流す
<!-- SECTION:NOTES:END -->
