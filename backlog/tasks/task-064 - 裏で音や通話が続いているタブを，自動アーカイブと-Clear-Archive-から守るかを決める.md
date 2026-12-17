---
id: TASK-064
title: 裏で音や通話が続いているタブを，自動アーカイブと Clear Archive から守るかを決める
status: To Do
assignee: []
created_date: '2026-12-17T04:09:47Z'
labels: []
dependencies: []
priority: low
ordinal: 70000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
選択していないタブは，裏で音が鳴っていても通話中でも，設定の時間（既定は 12 時間）を過ぎると自動でアーカイブされ，ページが閉じる．同期が有効なときは，別の Mac でも期限切れとして Archive に見え，そこで Clear Archive をすると削除が届き，鳴っているページが閉じる．Stable の条件ではない（design の決定，2026-12-17）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 音や通話が続くタブを自動アーカイブから守るかを，Arc の動作を調べて design が決めている
- [ ] #2 別の Mac の Clear Archive が，使用中のページを閉じてよいかを design が決めている
<!-- AC:END -->
