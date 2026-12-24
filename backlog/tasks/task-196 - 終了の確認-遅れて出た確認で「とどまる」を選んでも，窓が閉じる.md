---
id: TASK-196
title: '終了の確認: 遅れて出た確認で「とどまる」を選んでも，窓が閉じる'
status: To Do
assignee: []
created_date: '2026-12-24T20:28:48Z'
labels: []
dependencies: []
priority: low
ordinal: 202000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
CPU が忙しくてページの最初の返事が 500 ms より遅れると，Chromium が先に「閉じてよい」と決める．その後に確認が出ても，「とどまる」が効かない．TASK-191 の前からある Chromium の標準の動作．

確認済み
- 記録を足した版の負荷試験（data/quitfix-load2）の時間切れ 7 件は，全件で，確認が出る前に「閉じてよい」と決まった記録がある．

未確認
- 1 件（quitfix-load2 の 43/c2）は，確認の表示中に時間切れになった記録で，経路が違う可能性がある．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 遅れて出た確認で「とどまる」を選ぶと窓が残るか，決定の後は確認を出さないかを決めて，その通りに動く
- [ ] #2 応答しないページは，今までどおり閉じられる
<!-- AC:END -->
