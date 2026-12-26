---
id: TASK-251
title: 名前の欄に非常に長い文を貼ると，固まって終了する
status: To Do
assignee: []
created_date: '2026-12-26T06:29:04Z'
labels: []
dependencies: []
priority: medium
ordinal: 257000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認で，タブの名前の欄に 1,049,000 文字の ASCII を貼ると，約 1 分固まった後にアプリが終了した（data/kept-profile-hand/crash/Ararat-2026-12-25-220918.ips）．名前は保存されない．誤って大きいクリップボードを貼っただけで起きる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 名前の欄（タブ，フォルダ，Space，プロファイル）が受け取る長さに上限があり，固まらない
<!-- AC:END -->
