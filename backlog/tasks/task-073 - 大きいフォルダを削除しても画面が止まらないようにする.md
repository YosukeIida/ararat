---
id: TASK-073
title: 大きいフォルダを削除しても画面が止まらないようにする
status: Done
assignee: []
created_date: '2026-12-17T11:06:32Z'
updated_date: '2026-12-17T21:47:32Z'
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
- [x] #1 3,000 タブのフォルダの削除の準備が，今の約 38 秒から 1 秒未満になる
- [x] #2 入れ子のフォルダ，分割，アーカイブ済みのタブを含むランダムな木で，直す前と同じ結果になる
- [x] #3 100，300，1,000，3,000 件の時間が報告されている
- [x] #4 3,000 タブの Clear Today の準備が 1 秒未満になり，結果が直す前と同じである
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
フォルダは直った（3,000 件で 38.4 秒が 22 ms）．Clear Today を t1t2 が直している．

実装が終わった（syncfreeze-1.md の Round 3，snapshot 1a085912）．Clear Today は 3,000 件で 23 秒が 18 ms，自動アーカイブも 23 秒が 13 ms になった．審査は TASK-057 の部分 A の次．

審査で必須 1 件（syncfreeze-review-1.md）: live.rs の close_inverse が 2 乗の時間を使い，4,000 タブの Clear Today が 1.7〜2.0 秒かかる（M2）．t1t4 が finalstack で直す．

審査の必須の直しができた（finalstack-1.md の Review of 070 to 073，積み重ね fa919921）．2 回目の審査は finalstack-review-1.md の 5．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM で途中まで合格: 2,992 タブのフォルダの削除が両方に届いた（258a4564 のビルド，macOS 27.2.1，2 台，2026-12-18，vmfinal-design-1.md）．

design の VM で合格（2026-12-18，macOS 27.2.1，2 台）: 3,000 タブのスペースの削除は，確定したときに約 0.7 秒（条件は 1 秒未満）．

design が develop に統合した（8df44d0d，2026-12-18）．全試験と VM は合格．
<!-- SECTION:NOTES:END -->
