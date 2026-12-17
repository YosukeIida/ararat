---
id: TASK-065
title: 並べ替えだけの編集が別の Mac の移動を打ち消さず，受信したフォルダが薄く表示されないようにする
status: Done
assignee: []
created_date: '2026-12-17T04:20:39Z'
updated_date: '2026-12-17T12:24:32Z'
labels: []
dependencies: []
priority: medium
ordinal: 71000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-041 の VM の確認で見つかった 2 点（syncstall-6.md）．A が分割の中で並べ替え，B が後でそのタブを別のスペースに出しても，A が後から送ると，タブが最初のスペースの Today に出る．別の Mac から来たフォルダの行は，ずっと Unloaded として薄く描かれ，VoiceOver もそう読む．Stable の条件ではないが，TASK-053 の固定の前に行う（design の決定，syncstall-design-7.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 載せ直すとき，共有の親がすでに変わっていれば，順序だけの編集は項目を動かさない
- [x] #2 移動どうしの競合と，互いを見ずに両方が署名した場合は今の結果のままで，両方の Mac が一致する
- [x] #3 別の Mac から来たフォルダの行が，手元で作ったフォルダと同じ濃さで表示され，VoiceOver が Unloaded と読まない
- [x] #4 sync-protocol.md が日英で，場所は最後に編集したものではなく最後に署名したものが勝つと述べ，後の編集が残ると約束する文がない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が実装を始めた（syncreorder-implementation-1.md）．

t1t2 が実装した（syncreorder-1.md，snapshot 3c93ba00）．TASK-043 と一緒に 042，056，046 の上に載せ替え中（worktree treestack）．審査はまだである．

design の決定: TASK-043 と一緒に審査し，042，056，046 の後に取り込む．残る制限は直さず，別のタスクに記録した．

042，056，046 の上への載せ替えができた（treestack-1.md，snapshot a6b2625b）．b638e350 の上で，審査の任意の指摘 2 件（起動時の修復，ロックの試験）を t1t2 が直している（treemerge-implementation-1.md）．その後に審査する．

b638e350 の上で仕上げが終わった（treemerge-1.md，snapshot b6963285）．起動時の修復を書けなくても開く．受信と署名の間の編集の試験を足した．受信の時間は前の 1.10〜1.38 倍である．全試験を確認中で，TASK-063 の次に審査する．

載せ替えた版も承認された（treemerge-review-1.md，必須の修正なし）．origin/fix/sync-tree に push した（b88e5fd0）．design の merge と VM の確認を待つ．

develop に取り込まれた（merge 673d4c26）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の 5 項目に通った（synctree-design-6.md）．未確認: VoiceOver の読み上げ，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
