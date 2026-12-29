---
id: TASK-331
title: 保存データのファイルが壊れている時，何も表示せずに終了する
status: In Progress
assignee: []
created_date: '2026-12-29T22:30:43Z'
updated_date: '2026-12-29T22:30:44Z'
labels: []
dependencies: []
priority: medium
ordinal: 337000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: workspace.sqlite 自体が壊れて読めないと，起動時に標準エラー出力へ書いて終了する（macos/Sources/Ararat/main.swift:25-35，12204-12212）．利用者には，開いてもすぐ消えるアプリに見える．TASK-229 の調査で code から見つけた（reports/repair-leftovers-final.txt の 2）．なぜ: 原因も，データを残したまま何をすればよいかも分からない．終わり: 起動時に，何が読めないか，データに触っていない事，次にできる事を示す画面が出る．データは変えない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 壊れた workspace.sqlite で起動すると，説明の画面が出て，選ぶと終了し，元のファイルが 1 byte も変わっていない
<!-- AC:END -->
