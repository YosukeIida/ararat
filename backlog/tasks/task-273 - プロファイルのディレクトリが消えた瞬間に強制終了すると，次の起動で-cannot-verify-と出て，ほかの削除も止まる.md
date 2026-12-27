---
id: TASK-273
title: プロファイルのディレクトリが消えた瞬間に強制終了すると，次の起動で cannot verify と出て，ほかの削除も止まる
status: In Progress
assignee: []
created_date: '2026-12-27T05:41:23Z'
updated_date: '2026-12-27T10:23:20Z'
labels: []
dependencies: []
priority: low
ordinal: 279000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
data/gate035-hand/result.md の 4 の B．3 回中 2 回．Cancel Deletion で抜けられる．作り直された空のディレクトリが残る．あわせて A（確認の 0.15 秒以内の強制終了で，説明なしに残る）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 その瞬間に終了しても，次の起動で自動で終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（deletion-instant）に出した．0.0.12 向け

2026-12-27: 直し（pstack/deletion-instant/work，72c1f5d7）はレビュー合格（reports/deletion-instant-review-final.txt）．エンジンの作り直しと VM の profiledelete（removed を含む）が残る．A（確認の 0.15 秒以内の終了）は，記録の前なので今のままが正しい．気付き: MDM で管理する Mac だけ，版の更新の時の写し（Snapshots）に履歴が残り得る（Chromium の動作．前からある．再現はしていない）

2026-12-27: 0.0.12 の候補の VM（data/gate038-hand/result.md）で合格．残り: 公開前の全 VM
<!-- SECTION:NOTES:END -->
