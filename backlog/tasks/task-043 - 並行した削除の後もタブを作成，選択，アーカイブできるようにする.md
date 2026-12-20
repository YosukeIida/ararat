---
id: TASK-043
title: 並行した削除の後もタブを作成，選択，アーカイブできるようにする
status: Done
assignee: []
created_date: '2026-12-16T10:46:16Z'
updated_date: '2026-12-17T12:24:32Z'
labels: []
dependencies:
  - TASK-041
type: bug
ordinal: 49000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
914b528e からある 2 つの不具合で，TASK-041 の分析で見つかった（syncstall-1.md の 12 節）．(1) 一方がタブをフォルダへ移し，他方がそのフォルダを削除し，両方が署名済みだと，両方の Mac で check_tree が失敗し，新しいタブを作れなくなる．(2) space が並行して削除された後に残ったタブを，選択もアーカイブもできない．修復は sync-protocol.md の 128 行が derived view に求めている．
同期を案内する Stable の条件とする．(1) を先に直す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 (1) の手順の後も，両方の Mac で新しいタブを作れる
- [x] #2 (2) の手順の後も，残ったタブを選択とアーカイブができる
- [x] #3 両方の不具合に develop で失敗する決定的なテストがあり，修復後の表示が全端末で一致する
- [x] #4 2 台と 3 台のランダム試験が，この状態の後の操作も確かめる
- [x] #5 修復だけで生じた場所の違いは，受信後の再起動でも送られない．修復された項目をオーナーが実際に移した編集は送られる
- [x] #6 使えない祖先が親の親の場合，循環の一部の場合，両方の Mac が同時に行う場合も，両方の木が一致する
- [x] #7 2 万件のうち 1,000 件が壊れた状態での修復が 1 回の走査で終わり，壊れた項目がない場合に近い時間である
- [x] #8 sync-protocol.md の 128 行と 155 行の例外と，architecture.md の節の参照が，両言語で直っている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
復元とフォルダの削除が両方とも署名済みで，復元が勝った場合も (1) と同じ状態になる（syncstall-review-1.md の質問 4）．

分析と失敗するテストを先に始めた．branch は fix/sync-orphan-view（b9646825 から）．製品コードの変更は TASK-041 の後に行う．

分析が終わった（synctree-1.md）．原因は 1 つで，受信後の木の修復が表示用の写しにしか行われない．改名や URL の更新だけでも起きる．実装では，修復による場所の変更を TASK-040 の回収が編集とみなして送らないことを先に確かめる．修復は 1 回の走査で行う．失敗するテストは fix/sync-orphan-view の作業ツリーにある（未コミット）．

design の判断は synctree-design-1.md．A は TASK-041 と同じ規則．TASK-040 の回収は，端末内の記録を，共有の記録を修復した結果と比べる．移動の時計は共有の値と比べたままにする．画面のエラー表示はこの task では足さない．

実装を始めた（synctree-implementation-2.md，TASK-041 の snapshot 3371f31d の上）．

実装が届いた（synctree-2.md，snapshot 845548ee，TASK-041 の 3371f31d の上）．審査待ち（synctree-review-1.md）．復元でも見える場所を送ることと，TASK-040 のテスト 1 件の期待値の変更を，design に確認している（orch-to-design-synctree-2.md）．

design が 2 つの選び方と増えた時間を受け入れた（synctree-design-3.md）．新しい space へ移したフォルダがアーカイブに入る件（seed 2826）は，TASK-041 の今の修正で触る所なら直し，違えば小さい task に分ける．

TASK-041 の最後の直しを取り込んだ（snapshot c9f7a164）．1 回目の審査を待つ（synctree-review-1.md）．直した後のコードでは，3 台 1,000 件と 2 台 2,000 件の乱数試験がまだで，t1t2 が統合の後に走らせる．

直した後のコードの乱数試験（3 台 1,000 件，2 台 2,000 件，それぞれピン欠落なしとあり）は失敗 0（syncstall-5.md）．t1t2 が，承認された TASK-041 と develop の上への載せ替えを始めた（worktree synctreemerge，synctree-implementation-4.md）．

TASK-041 と develop の上への載せ替えができた（synctree-4.md，snapshot 34a4634f）．TASK-041 の乱数試験 1 件と TASK-040 の試験 1 件の期待を，TASK-043 の規則に合わせて変えている．この状態を審査する．

t1t3 が審査を始めた．

審査と並行して，042，056，046 の上への載せ替えを t1t2 が始めた．

取り込みの順は 049・061，中継，042・056・046（1 つの SHA），043・065，063，059（order-design-1.md）．

審査で承認された（synctree-review-1.md，必須の修正なし）．042，056，046 の上に載せ替えた後，差分をもう一度見る．

042，056，046 の上への載せ替えができた（treestack-1.md，snapshot a6b2625b）．b638e350 の上で，審査の任意の指摘 2 件（起動時の修復，ロックの試験）を t1t2 が直している（treemerge-implementation-1.md）．その後に審査する．

b638e350 の上で仕上げが終わった（treemerge-1.md，snapshot b6963285）．起動時の修復を書けなくても開く．受信と署名の間の編集の試験を足した．受信の時間は前の 1.10〜1.38 倍である．全試験を確認中で，TASK-063 の次に審査する．

載せ替えた版も承認された（treemerge-review-1.md，必須の修正なし）．origin/fix/sync-tree に push した（b88e5fd0）．design の merge と VM の確認を待つ．

develop に取り込まれた（merge 673d4c26）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の 5 項目に通った（synctree-design-6.md）．未確認: VoiceOver の読み上げ，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
