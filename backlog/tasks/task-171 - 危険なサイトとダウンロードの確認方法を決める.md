---
id: TASK-171
title: 危険なサイトとダウンロードの確認方法を決める
status: Done
assignee: []
created_date: '2026-12-24T02:03:41Z'
updated_date: '2026-12-27T17:02:46Z'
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
- [x] #1 使える情報源を，費用，利用の条件，送る情報で比べ，owner が選んでいる
- [x] #2 選んだ方法で，危険なサイトとダウンロードに警告が出ることを確かめている．使わないと決めた場合は，設計書の条件を直している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: ownerの指示でMediumに上げた（designが選んだ）．Stableの前に扱う決定だったが，Stableは公開済み．先に#1の比較だけを進め，情報源はownerが選ぶ

2026-12-27: #1 の比較だけを Claude（safe-browsing-options）に出した．情報源は owner が選ぶ

2026-12-27: #1 の比較ができた（docs/reviews/2026-12-27-safe-browsing-options.ja.md）．勧め: Google Safe Browsing v5 の，端末に一覧を置く方式．API キーを使わないという 2026-12-05 の決定を変えることになる．owner の決定待ち

2026-12-28: owner の決定: Google Safe Browsing は使わない（v5 も API キーも）．理由: API キーの発行と管理の手間に見合わない．利用者が増えた時か要望が出た時に見直す．設計書の条件を外し，README（英日）に，危険なサイトの警告が無いことを書いた（0.0.13 の束）．285 は予定どおり 0.0.13
<!-- SECTION:NOTES:END -->
