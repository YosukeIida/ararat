---
id: TASK-083
title: Clear Archive で，入れ子の Archive のフォルダの記録も消す
status: In Progress
assignee: []
created_date: '2026-12-17T16:27:55Z'
updated_date: '2026-12-17T21:06:17Z'
labels: []
dependencies: []
priority: low
ordinal: 89000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
スペースを消して Archive に入ったフォルダは，Clear Archive で中のタブが消えた後も，フォルダの記録だけが 2 台に残る．画面の一覧には出ないが，確認の件数には数えられる（finalstack-review-1.md の nit 9．前の版も同じ）．TASK-072 の直し（分割とフォルダをまとめて消す）の後に，まだ起きるかを先に確かめる．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Clear Archive の後に，対象だったフォルダの記録が残らない
- [ ] #2 確認の件数と，消える件数が合う
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が着手（foldersleft-implementation-1.md，34978b44 の上）．記録の形を変えずに直せない場合は止めて報告する．

t1t2 が固定の版で再現し，直した（foldersleft-1.md の A，snapshot 99fcac13）．説明の「確認の件数には数えられる」は誤りで，確認の一覧にフォルダは入っていなかった．直した後は一覧に入り，両方の Mac から消える．空のフォルダだけが残っている場合は，次に Clear Archive を行うときに消える（ボタンは無効のまま）．審査は Stable の後に入れる積み重ねの上で行う（afterstable-implementation-1.md）．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．
<!-- SECTION:NOTES:END -->
