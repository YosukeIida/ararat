---
id: TASK-196
title: '終了の確認: 遅れて出た確認で「とどまる」を選んでも，窓が閉じる'
status: Done
assignee: []
created_date: '2026-12-24T20:28:48Z'
updated_date: '2026-12-27T16:38:55Z'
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
- [x] #1 遅れて出た確認で「とどまる」を選ぶと窓が残るか，決定の後は確認を出さないかを決めて，その通りに動く
- [x] #2 応答しないページは，今までどおり閉じられる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 直しが届いた（pstack/quit-stay/work，72944abb）．閉じる時の最初の返事を 2 秒まで待ち，決定の後に届いた確認は出さない．エンジンの作り直しと VM の確認が残る．preview.6 の後に行う

2026-12-27: 0.0.12 の候補の VM（data/gate038-hand/result.md）で合格．残り: 公開前の全 VM

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
