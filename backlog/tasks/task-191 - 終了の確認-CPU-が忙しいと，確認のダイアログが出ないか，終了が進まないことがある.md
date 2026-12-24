---
id: TASK-191
title: '終了の確認: CPU が忙しいと，確認のダイアログが出ないか，終了が進まないことがある'
status: To Do
assignee: []
created_date: '2026-12-24T14:40:48Z'
labels: []
dependencies: []
priority: medium
ordinal: 197000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
CPU が忙しい時に終了を試すと，離脱の確認のダイアログが期待より少ないか，時間切れになる．保存データの変化とクラッシュは無い．

- 91eda417，macOS 27 の VM で，CPU の数の 2 倍の処理を走らせ，quit-multiple を c1 と c2 で 60 回ずつ: 12 回が不合格．
- 内訳: ダイアログの不足が 9 回（うち時間切れ 7 回），closing の通知の順だけの違いが 3 回．
- 負荷の無い gate026 でも，c2-quit-empty-same-profile で 2 回目のダイアログが出なかったことが 1 回ある．
- 未確認: 製品で終了が止まるのか，試験の時間の上限が短いだけか．Preview でも同じか．
- 結果: data/gate026-quit-load．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 時間切れの時に，終了の処理が止まっているか，遅いだけかを区別している
- [ ] #2 ダイアログが出ない時に，ページの離脱の確認を飛ばして閉じる経路があるかを確認している
- [ ] #3 製品の問題なら直し，試験の問題なら上限か待ち方を直している
<!-- AC:END -->
