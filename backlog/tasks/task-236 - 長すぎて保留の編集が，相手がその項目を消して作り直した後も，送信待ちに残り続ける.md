---
id: TASK-236
title: 長すぎて保留の編集が，相手がその項目を消して作り直した後も，送信待ちに残り続ける
status: Review
assignee: []
created_date: '2026-12-26T00:08:22Z'
updated_date: '2026-12-26T03:59:23Z'
labels:
  - unit:stuck-held-edit
dependencies: []
priority: medium
ordinal: 242000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の試験の戻し（world-port-3）と TASK-230 で見つかった．前からある．タブを長すぎる題名か URL に変えて保留にし，ほかの Mac が同じ項目を削除してから復元すると，保留が 1 件残り続け，Sync が Up to date にならない．短い題名に直しても古い保留が残る．docs/sync-protocol.md:78 は，消された行への編集は完了とすると定める．再現は data/task214/failing-3.patch の deletion_and_recreation_never_receive_the_saved_edit．あわせて確かめる: 親が消えた分割の修復で，送信側だけ Archive に入り 2 台の表示が分かれる場面（legacy の a_broken_parent_chain_is_repaired_before_sealing．製品の操作で起きるかは未確認）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 消されて作り直された項目への古い保留が送信待ちから消え，Up to date になる
- [ ] #2 利用者の長い題名が知らせなく失われない．失う時は知らせる
- [ ] #3 親が消えた分割の場面が，製品の操作で起きるかが決まっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しが届いた（stuck-held-edit，e4b0ecb4）．捨てた編集は，今ある「Tab deleted on another Mac」の通知で，題名と URL を残して知らせる．親が消えた分割の場面は，製品の操作では作れない．Claude がレビュー中
<!-- SECTION:NOTES:END -->
