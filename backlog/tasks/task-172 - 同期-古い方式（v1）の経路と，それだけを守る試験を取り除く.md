---
id: TASK-172
title: '同期: 古い方式（v1）の経路と，それだけを守る試験を取り除く'
status: Done
assignee: []
created_date: '2026-12-24T02:03:42Z'
updated_date: '2026-12-25T10:20:27Z'
labels: []
dependencies: []
priority: medium
ordinal: 178000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
本番のグループは 0 件で，docs/sync-redesign.md:7 は互換の処理を作らないと決めている．それでも server/src/routes.ts と streams.ts，core/ararat-core/src/sync/transport.rs などに旧方式の経路が残り，試験も二重に流れている．owner の決定（2026-12-24）: 旧方式の試験は外してよい．前提が変わった試験は見直す．Preview の後に統合する．/v1/time と，署名の名前（ararat-sync/v1/...）は新しい方式も使うので，使い道を確かめて残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 新しい方式が使わない旧方式の経路を，中継とアプリから消している
- [x] #2 旧方式だけを守る試験を消し，消した試験と理由を commit log に書いている
- [x] #3 新しい方式の全試験が通り，消す前と後の試験の時間を記録している
- [x] #4 旧方式の記録に基づく TASK-069，076，079 が今も起きるかを確かめ，起きない物は閉じる案を出している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装と審査が済み．同期の組の task で統合する

2026-12-25: 実装と審査は済み，全試験も合格（8e872fb8）．乱数 500 種（TASK-194）の後に統合する

2026-12-25: develop に統合した（caf4416e）．残りは条件の照合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．#1 は中継だけ済み．アプリの core に残る旧経路（transport.rs の /v1/groups，/v1/recovery）は TASK-214 が消す．
<!-- SECTION:NOTES:END -->
