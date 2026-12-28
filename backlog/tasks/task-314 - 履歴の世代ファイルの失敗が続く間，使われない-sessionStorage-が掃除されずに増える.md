---
id: TASK-314
title: 履歴の世代ファイルの失敗が続く間，使われない sessionStorage が掃除されずに増える
status: To Do
assignee: []
created_date: '2026-12-28T18:28:55Z'
labels: []
dependencies: []
priority: low
ordinal: 320000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-310 の再レビュー（reports/session-storage-review-2-final.txt の後でよい指摘）から．code を読んだ判断で，再現はしていない．ararat_history_files.cc の Ensure と SessionIds．消せない余分なファイルが 1 つあるだけでも起きる．失敗が解消すれば，次にプロファイルを読み込む時に消える．あわせて，残る項目も扱うようになった cleanup_removed_items の名前を実態に合わせる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 余分な履歴ファイルを消せないだけの時は，掃除と ID の保存が続く
- [ ] #2 ID の一覧を読めない時は，復元の対象を消さない
<!-- AC:END -->
