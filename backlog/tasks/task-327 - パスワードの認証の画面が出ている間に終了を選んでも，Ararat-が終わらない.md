---
id: TASK-327
title: パスワードの認証の画面が出ている間に終了を選んでも，Ararat が終わらない
status: In Progress
assignee: []
created_date: '2026-12-29T16:31:41Z'
updated_date: '2026-12-29T17:47:04Z'
labels: []
dependencies: []
priority: low
ordinal: 333000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
実際のアプリの確認（reports/upgrade-0020-final.txt の 5）で見つかった．設定の Passwords で macOS の認証の画面が出ている時に終了を選ぶと，20 秒待っても終わらなかった．前の版との比較はしていない．認証を取り消せば終わるかも未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 認証の画面の間に終了を選ぶと，画面が閉じて Ararat が終わる．macOS が止めていて直せない時は，その根拠を記録する
<!-- AC:END -->
