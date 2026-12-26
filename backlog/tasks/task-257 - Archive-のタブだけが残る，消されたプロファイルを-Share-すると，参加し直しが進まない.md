---
id: TASK-257
title: Archive のタブだけが残る，消されたプロファイルを Share すると，参加し直しが進まない
status: Done
assignee: []
created_date: '2026-12-26T08:42:51Z'
updated_date: '2026-12-26T11:30:18Z'
labels:
  - unit:keep-archived-profile
dependencies: []
priority: high
ordinal: 263000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補の VM（data/gate030-hand/result.md の 5，画像 2-04，2-04b，2-04c）で見つかった．B に，Space が無く Archive のタブだけのプロファイル（A で消した物）がある．Fay と Work を Share し，場所の質問に答えると，This Mac でも Other Macs でも「These tabs or link rules cannot be combined.」で進めない．B でそのプロファイルを消すと進めた．TASK-164 の機能の残り
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Archive のタブだけのプロファイルを Share して，参加が終わる．タブは Archive に残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた

2026-12-26: 直しが届いた（94af0746，製品 3 行）．原因: Archive の配置の比較が，Share で付く新しい論理 ID を見ていなかった．中継の kept_profile_test 15 件が合格．Claude がレビュー中（keep-archived-review）

2026-12-26: develop に統合した．Claude のレビューは止める指摘 0 件（reports/keep-archived-review-final.txt）．次の VM で，result.md の 5 の順を見る

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
