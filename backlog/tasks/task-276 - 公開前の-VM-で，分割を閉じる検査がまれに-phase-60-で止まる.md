---
id: TASK-276
title: 公開前の VM で，分割を閉じる検査がまれに phase 60 で止まる
status: In Progress
assignee: []
created_date: '2026-12-27T08:00:13Z'
updated_date: '2026-12-27T13:29:22Z'
labels: []
dependencies: []
priority: medium
ordinal: 282000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
12 月 20 日以降の 98 回のうち 2 回（data/gate025-vm-27-all の c2-close-selection-resolved，data/gate036-vm-27-all の c2-close-selection-registered）．どちらも窓がキーでなく，手前が Finder で，選択が空．計算機の負荷が高い時に見えた．続けて 12 回流すと合格した．アプリと検査のどちらの問題かは未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 原因が分かり，アプリの問題なら直っている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: ownerの指示でMediumに上げた（designが選んだ）．公開前の検査が不定期に止まり，アプリの問題かどうかが未確認．VMが空いてから調べる

2026-12-27: Codex（check-races）に出した．gate040 の quit-empty-other-profile の早すぎる数えも一緒に見る

2026-12-27: 2 件とも検査の側の早すぎる判定と分かり，直した（a40bb23a）．親が差分を読み，0.0.13 の束に入れた．アプリの通常の動作は変えていない．残り: Swift の build，VM
<!-- SECTION:NOTES:END -->
