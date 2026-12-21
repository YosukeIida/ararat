---
id: TASK-083
title: Clear Archive で，入れ子の Archive のフォルダの記録も消す
status: Done
assignee: []
created_date: '2026-12-17T16:27:55Z'
updated_date: '2026-12-18T05:09:41Z'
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
- [x] #1 Clear Archive の後に，対象だったフォルダの記録が残らない
- [x] #2 確認の件数と，消える件数が合う
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が着手（foldersleft-implementation-1.md，34978b44 の上）．記録の形を変えずに直せない場合は止めて報告する．

t1t2 が固定の版で再現し，直した（foldersleft-1.md の A，snapshot 99fcac13）．説明の「確認の件数には数えられる」は誤りで，確認の一覧にフォルダは入っていなかった．直した後は一覧に入り，両方の Mac から消える．空のフォルダだけが残っている場合は，次に Clear Archive を行うときに消える（ボタンは無効のまま）．審査は Stable の後に入れる積み重ねの上で行う（afterstable-implementation-1.md）．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e，foldersleft-1.md の手順）で合格: Trip（親，空，タブ入りのフォルダ）を消すと，確認一覧にフォルダ 3 件とタブが出て，別プロファイルのタブは出ない．確定直後に再起動しても，両方の Mac で 4 件と開閉状態が消え，残すタブは残った．オフラインの B1 がタブを Trip2 へ移し，A1 が Trip2 を消して確定すると，両方でタブは Today に残り，4 件は両方から消えた．フォルダの削除とそこへの移動を互いに受信せずに署名し，削除を先に届けても両方の Today に出た．逆の順は試していない．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．
<!-- SECTION:NOTES:END -->
