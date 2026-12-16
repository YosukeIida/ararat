---
id: TASK-042
title: 送信が保留された編集をオーナーが確かめて解決できるようにする
status: To Do
assignee: []
created_date: '2026-12-16T10:14:09Z'
updated_date: '2026-12-16T15:51:23Z'
labels: []
dependencies:
  - TASK-041
type: bug
ordinal: 48000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
送信待ちの行が不正な参照や 1 MiB の上限超過で送れないとき，設定の同期の画面には件数とエラーが出るが，どの項目かは分からず，解決する操作もない．後続の送信も止まる．編集は手元に残る．TASK-040 の 2 回目のレビューで見つかった．
同期を案内する Stable の条件とする．design が条件から外すのは，アプリでできる編集ではこの状態にならないと TASK-041 の分析が示した場合だけである．上限超過は TASK-041 の原因とは別なので，通常の編集（とても長い URL やタイトルのタブなど）で 1 MiB を超えうるかを分けて判断する．
TASK-041 の分析が出るまで実装を始めない．仕様は syncstall-design-2.md の 2 節．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 保留されている項目とその理由を，オーナーが画面で確かめられる
- [ ] #2 オーナーが保留を解決でき，知らないうちに編集が失われない
- [ ] #3 保留の行を越えて無関係な後の編集を送ってよいかが，sync-protocol.md に基づいて決まり，結果が文書と一致する
- [ ] #4 不正な参照と上限超過のそれぞれに，保留から解決までのテストがある
- [ ] #5 Today のクリア，space の削除，Arc の取り込みなどの大きな操作が 1 MiB 以下の行に分かれ，途中まで届いた状態も別の Mac で有効である
- [ ] #6 上限を超えた 1 項目が無関係な編集を止めず，短くすると送れる
- [ ] #7 編集が送れずに残っている間，設定に Independently verified と表示しない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Stable の条件のままとする（syncstall-design-3.md）．Today のクリアは 2,000 タブで送れ，2,100 タブで 1 MiB を超えた（syncstall-1.md の 9 節）．

TASK-040 は参照待ちの編集を保留しない形になったので，この task の対象は上限を超えた行と，新しい schema による blocked の行である．
<!-- SECTION:NOTES:END -->
