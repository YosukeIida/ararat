---
id: TASK-065
title: 並べ替えだけの編集が別の Mac の移動を打ち消さず，受信したフォルダが薄く表示されないようにする
status: To Do
assignee: []
created_date: '2026-12-17T04:20:39Z'
updated_date: '2026-12-17T07:08:01Z'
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
- [ ] #1 載せ直すとき，共有の親がすでに変わっていれば，順序だけの編集は項目を動かさない
- [ ] #2 移動どうしの競合と，互いを見ずに両方が署名した場合は今の結果のままで，両方の Mac が一致する
- [ ] #3 別の Mac から来たフォルダの行が，手元で作ったフォルダと同じ濃さで表示され，VoiceOver が Unloaded と読まない
- [ ] #4 sync-protocol.md が日英で，場所は最後に編集したものではなく最後に署名したものが勝つと述べ，後の編集が残ると約束する文がない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が実装を始めた（syncreorder-implementation-1.md）．

t1t2 が実装した（syncreorder-1.md，snapshot 3c93ba00）．TASK-043 と一緒に 042，056，046 の上に載せ替え中（worktree treestack）．審査はまだである．

design の決定: TASK-043 と一緒に審査し，042，056，046 の後に取り込む．残る制限は直さず，別のタスクに記録した．

042，056，046 の上への載せ替えができた（treestack-1.md，snapshot a6b2625b）．b638e350 の上で，審査の任意の指摘 2 件（起動時の修復，ロックの試験）を t1t2 が直している（treemerge-implementation-1.md）．その後に審査する．
<!-- SECTION:NOTES:END -->
