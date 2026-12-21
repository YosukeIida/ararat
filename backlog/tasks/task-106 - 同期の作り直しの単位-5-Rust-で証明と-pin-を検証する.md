---
id: TASK-106
title: '同期の作り直しの単位 5: Rust で証明と pin を検証する'
status: Review
assignee: []
created_date: '2026-12-21T05:36:15Z'
updated_date: '2026-12-21T05:53:40Z'
labels: []
dependencies:
  - TASK-103
ordinal: 112000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 5．§3 の検証（pin からの manifest の連鎖，各 revision の権限，他の書き手の位置が親の manifest と合うこと，葉の変更から root を再計算）を Rust の core に作る．TASK-077 の d2（Keychain の世代を進め，戻した DB の写しを拒む）もここに入る．単位 2 の試験ベクトルの上に乗る．旧経路は単位 14 まで残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 pin から新しい状態までの連鎖を検証し，一覧の欠落，改変，分岐，巻き戻しを拒否する試験がある
- [ ] #2 通常の確定ごとに，他の書き手の位置が親の manifest と合うことを確かめている
- [ ] #3 最大の状態（10 万項目）での root の計算時間を測っている
- [ ] #4 d2: Keychain の世代を進め，戻した DB の写しを拒むことが試験で確かめられている（TASK-077 AC #3）
- [ ] #5 旧経路の試験がすべて通る
<!-- AC:END -->
