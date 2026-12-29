---
id: TASK-326
title: 青い Space の暗い表示で，Archive と Downloads の検索欄の見本の文字を読みやすくする
status: Done
assignee: []
created_date: '2026-12-29T16:31:40Z'
updated_date: '2026-12-29T22:39:08Z'
labels: []
dependencies: []
priority: low
ordinal: 332000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-323 の残り．実際のアプリの確認（reports/upgrade-0020-final.txt）で，コントラスト約 3.3（0.0.17 は約 1.7）．欄の背景に Space の色が透ける．色のある Space の上でも，描いた画素で 4.5 以上にする
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 代表の色の Space（青，赤，黄，緑）の明暗で，Archive と Downloads の検索欄の見本の文字が 4.5 以上
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
commit 6ab4736c1．暗い表示の欄だけ不透明にした．直す前 黄 2.0，緑 2.4，青 3.3，赤 3.6 → 4.9．明るい表示は 6.0 で変えていない．次の束に入れる

実際のアプリでの確認に合格（0.0.21 の候補，reports/upgrade-0021-final.txt．321 は中継の試験で確認）

2026-12-30: 0.0.21 Preview（v0.0.21-preview.1）で公開した
<!-- SECTION:NOTES:END -->
