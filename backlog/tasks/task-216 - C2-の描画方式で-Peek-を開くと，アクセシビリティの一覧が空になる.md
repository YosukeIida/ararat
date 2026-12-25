---
id: TASK-216
title: C2 の描画方式で Peek を開くと，アクセシビリティの一覧が空になる
status: In Progress
assignee: []
created_date: '2026-12-25T04:00:42Z'
updated_date: '2026-12-25T10:37:50Z'
labels:
  - unit:peek-c2-accessibility
dependencies: []
priority: low
ordinal: 222000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-215 の VM の確認（reports/verify-vm-after-sync-3.txt の手順 6）で見つかった．起動の引数 --ararat-compositor=c2 で動かし，Peek を開いている間，窓の直下の AXGroup の子が空になり，Peek とサイドバーのボタンが抜ける．Peek を閉じると戻る．TASK-215 の変更の前からある．C1 では起きない．画像は data/as3-hand/215-6-c2-*．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 C2 で Peek を開いている間も，Peek のボタンがアクセシビリティの一覧に出る
- [ ] #2 Peek の後ろの操作できない部分は，一覧に出ないか，操作できないと分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 原因の調査を子（DeepSeek．読むだけ）に渡した
<!-- SECTION:NOTES:END -->
