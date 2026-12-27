---
id: TASK-171
title: 危険なサイトとダウンロードの確認方法を決める
status: In Progress
assignee: []
created_date: '2026-12-24T02:03:41Z'
updated_date: '2026-12-27T13:20:03Z'
labels: []
dependencies: []
priority: medium
ordinal: 177000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/architecture.md:154,316,389 は，URL とダウンロードの評判の確認を日常利用の条件にしているが，task が無かった（2026-12-24 の設計の審査で判明）．今は Google の API キーを使わず，危険サイトの一覧を更新していない．owner の決定（2026-12-24）: 急がない．Stable の前に扱う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 使える情報源を，費用，利用の条件，送る情報で比べ，owner が選んでいる
- [ ] #2 選んだ方法で，危険なサイトとダウンロードに警告が出ることを確かめている．使わないと決めた場合は，設計書の条件を直している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: ownerの指示でMediumに上げた（designが選んだ）．Stableの前に扱う決定だったが，Stableは公開済み．先に#1の比較だけを進め，情報源はownerが選ぶ

2026-12-27: #1 の比較だけを Claude（safe-browsing-options）に出した．情報源は owner が選ぶ
<!-- SECTION:NOTES:END -->
