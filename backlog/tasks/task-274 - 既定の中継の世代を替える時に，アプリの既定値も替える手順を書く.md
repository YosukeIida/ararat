---
id: TASK-274
title: 既定の中継の世代を替える時に，アプリの既定値も替える手順を書く
status: Review
assignee: []
created_date: '2026-12-27T06:00:55Z'
updated_date: '2026-12-27T13:20:03Z'
labels: []
dependencies: []
priority: medium
ordinal: 280000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
easy-sync のレビューで見つかった．世代を新しくする手順（docs/sync-operator.md）に，core/ararat-core/src/sync/setup.rs の既定値の変更と新しい版の公開が無い．TASK-139 を入れる時に，新しいグループを始める画面を，コマンドと Paste の形に合わせる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 手順書どおりに世代を替えると，新しく設定する Mac が値を入れずに参加できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: ownerの指示でMediumに上げた（designが選んだ）．グループの作成に失敗すると世代を新しくする必要があり，今の手順書では，その後に設定するMacが参加できない

2026-12-27: 手順は TASK-139 と一緒に書いた（docs/sync-operator，docs/sync-protocol の英日．DEFAULT_GENERATION の変更，新版の公開，sync-operator の再インストール）．0.0.12 に入る．公開したら Done にする
<!-- SECTION:NOTES:END -->
