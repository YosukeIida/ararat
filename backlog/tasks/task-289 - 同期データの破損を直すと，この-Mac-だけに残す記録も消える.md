---
id: TASK-289
title: 同期データの破損を直すと，この Mac だけに残す記録も消える
status: In Progress
assignee: []
created_date: '2026-12-27T17:04:54Z'
updated_date: '2026-12-27T23:57:52Z'
labels: []
dependencies: []
priority: medium
ordinal: 295000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-286 のレビューで見つかった．前からの動きで，コードの確認だけ（damage.rs:106）．次の参加で，この Mac だけだったタブが既定で共有になる．確認の画面には Share with other Macs と出る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 破損を直した後も，除外が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner の承認で Medium に上げた．2 台で同期を始める前後に当たりうる，「この Mac だけ」の扱いの問題

2026-12-28: Codex（damage-keep-local）に出した．0.0.14 向け

2026-12-28: 直しが届いた（6a3f5787f．core 1,366 合格）．破損の直しと，参加の取り消しで，除外の記録を保つ．レビュー中（damage-keep-local-review）

2026-12-28: レビューで止める 1 件（同期位置だけの破損を直した時，除外の記録も読めないと，全項目が確認なしに非共有になり，共有が黙って止まる）．damage-keep-local-2（Codex medium）が直している

2026-12-28: 止める 1 件を直した（37d37ecd8．core 1,370 合格）．0.0.14 の束に合流．直した所だけを確認中（damage-keep-local-check，medium）
<!-- SECTION:NOTES:END -->
