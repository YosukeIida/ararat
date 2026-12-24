---
id: TASK-187
title: プライベートの窓の新規ページで，文字が背景に埋もれて読めない
status: To Do
assignee: []
created_date: '2026-12-24T12:26:48Z'
labels: []
dependencies: []
priority: medium
ordinal: 193000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
明るい外観の macOS 27 で，プライベートの窓を開くと，新規ページ（You've gone Incognito）の背景が白く，文字が薄い灰色になり，ほとんど読めない．暗い配色の文字に，暗い背景が付いていない見込み（未確認）．int/after-preview-1 の画面確認で見つけた（2026-12-24）．この版の差分は新規ページに触れていないので前からある見込みだが，以前の版では確かめていない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 明暗の両方の外観で，プライベートの新規ページの文字が読める（コントラスト比 4.5:1 以上）
- [ ] #2 以前の版で起きるかを確認し，原因を記録している
<!-- AC:END -->
