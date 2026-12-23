---
id: TASK-144
title: フレーズでの復旧と端末の削除で，残すと選んだ Mac が外す一覧に入らないようにする
status: Done
assignee: []
created_date: '2026-12-23T05:10:34Z'
updated_date: '2026-12-23T07:35:00Z'
labels: []
dependencies:
  - TASK-118
priority: high
ordinal: 150000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 284，VM の確認 3，ce34a64f）．

Join with a recovery phrase で失った Mac を選び，「Keep Mac …」に印を付けて進むと，10 回のうち 2 回，印を付けた Mac が確認の画面の「Devices to remove」に載り，「Devices to keep」が出なかった．確認で取り消したので，そのまま進めて実際に外れるかは見ていない．印が入らなかった可能性も残る．

候補（未確定）: (1) シートが古い @State の keep で作られ，表示だけが誤る（SyncSettingsPane.swift），(2) reviewRecovery が更新のたびに keep を空で書いてから戻し，その間か失敗の後の値が残る（WorkspaceSync.swift）．

根拠: design-to-orch-keep-284.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 原因が，表示だけの誤りか，実際に外れるのかまで分かっている
- [x] #2 確認の画面の一覧と，確定で使う選択が同じ 1 つの値で，違えば実行しない．復旧と，端末の削除・フレーズの変更の両方
- [x] #3 空でない keep で，確認の一覧，更新をはさんだ後の選択，確定の後の名簿を確認する試験がある
- [x] #4 design の VM の確認で，繰り返しても残す Mac が外す一覧に出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23（決定 288）: 条件は，アプリを起動してから確認の画面を初めて開いた時（初回の 3 回はすべて誤り，2 回目以降の 8 回は正しい）．印は入っていた．**フレーズでの参加では誤るのは表示だけ**で，誤った一覧のまま進めても，選んだ 1 台だけが外れ，残した 6 台は残った．シートが古い @State の keep を読むため（候補 1）と見られる．端末の削除は確定にも同じ値を使うので，実際に外れないかを初回の試験で確認する．

2026-12-23: develop に統合した（6b9d183f）．誤りは復旧の初回の表示だけで，実際の除外は正しかった．端末の削除は初回も正しい．初回のシートは試験で開けないため，シートが keep を読まないことをソースで確認する．残り: #4（VM）．審査: reports/syncrecover-review-57.md．

2026-12-23（決定 295）: 6b9d183f の VM で，起動直後の初回を 2 回見て，残す 6 台と外す 1 台が正しく出た．実行しても，選んだ 1 台だけが外れた．
<!-- SECTION:NOTES:END -->
