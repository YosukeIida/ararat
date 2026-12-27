---
id: TASK-274
title: 既定の中継の世代を替える時に，アプリの既定値も替える手順を書く
status: To Do
assignee: []
created_date: '2026-12-27T06:00:55Z'
labels: []
dependencies: []
priority: low
ordinal: 280000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
easy-sync のレビューで見つかった．世代を新しくする手順（docs/sync-operator.md）に，core/ararat-core/src/sync/setup.rs の既定値の変更と新しい版の公開が無い．TASK-139 を入れる時に，新しいグループを始める画面を，コマンドと Paste の形に合わせる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 手順書どおりに世代を替えると，新しく設定する Mac が値を入れずに参加できる
<!-- AC:END -->
