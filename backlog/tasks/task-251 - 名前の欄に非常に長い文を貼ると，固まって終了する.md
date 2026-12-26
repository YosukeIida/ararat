---
id: TASK-251
title: 名前の欄に非常に長い文を貼ると，固まって終了する
status: In Progress
assignee: []
created_date: '2026-12-26T06:29:04Z'
updated_date: '2026-12-26T18:13:44Z'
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

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 名前の欄（タブ，お気に入り，フォルダ，Space，プロファイル）を UTF-8 で 4,096 バイトまでにした．貼り付けの途中で切り，文字の途中では切らない．Swift 1,611 件が合格．次の候補の VM で，1,049,000 文字の貼り付けと Settings の欄の見た目を見てから Done にする
<!-- SECTION:NOTES:END -->
