---
id: TASK-073
title: 大きいフォルダを削除しても画面が止まらないようにする
status: In Progress
assignee: []
created_date: '2026-12-17T11:06:32Z'
updated_date: '2026-12-17T15:58:40Z'
labels: []
dependencies: []
priority: medium
ordinal: 79000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
3,000 タブのフォルダを削除すると，編集の準備に約 38 秒かかり，その間の次の操作で画面が止まる．Clear Today も同じ理由で 3,000 タブに約 28 秒かかる．同期していなくても起き，公開版にもある．子 1 件ごとに木の全体を調べるためである（edit.rs の delete_folder と Clear Today，syncfreeze-1.md）．1 回の操作で調べるのを 1 回にする．TASK-070 と同じ単位で，別の commit として直す．Stable の条件ではない（syncfreeze-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 3,000 タブのフォルダの削除の準備が，今の約 38 秒から 1 秒未満になる
- [ ] #2 入れ子のフォルダ，分割，アーカイブ済みのタブを含むランダムな木で，直す前と同じ結果になる
- [ ] #3 100，300，1,000，3,000 件の時間が報告されている
- [ ] #4 3,000 タブの Clear Today の準備が 1 秒未満になり，結果が直す前と同じである
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
フォルダは直った（3,000 件で 38.4 秒が 22 ms）．Clear Today を t1t2 が直している．

実装が終わった（syncfreeze-1.md の Round 3，snapshot 1a085912）．Clear Today は 3,000 件で 23 秒が 18 ms，自動アーカイブも 23 秒が 13 ms になった．審査は TASK-057 の部分 A の次．

審査で必須 1 件（syncfreeze-review-1.md）: live.rs の close_inverse が 2 乗の時間を使い，4,000 タブの Clear Today が 1.7〜2.0 秒かかる（M2）．t1t4 が finalstack で直す．

審査の必須の直しができた（finalstack-1.md の Review of 070 to 073，積み重ね fa919921）．2 回目の審査は finalstack-review-1.md の 5．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．
<!-- SECTION:NOTES:END -->
