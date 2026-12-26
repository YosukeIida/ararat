---
id: TASK-236
title: 長すぎて保留の編集が，相手がその項目を消して作り直した後も，送信待ちに残り続ける
status: Done
assignee: []
created_date: '2026-12-26T00:08:22Z'
updated_date: '2026-12-26T06:29:08Z'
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
- [x] #1 消されて作り直された項目への古い保留が送信待ちから消え，Up to date になる
- [x] #2 利用者の長い題名が知らせなく失われない．失う時は知らせる
- [x] #3 親が消えた分割の場面が，製品の操作で起きるかが決まっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しが届いた（stuck-held-edit，e4b0ecb4）．捨てた編集は，今ある「Tab deleted on another Mac」の通知で，題名と URL を残して知らせる．親が消えた分割の場面は，製品の操作では作れない．Claude がレビュー中

2026-12-26: レビュー（reports/stuck-held-edit-review-final.txt）で，統合を止める点が 2 件: ほかの Mac が同じ ID の生きた項目を取り込んだだけで，保留の編集が捨てられる．フォルダの長い名前が知らせなく消える．親が直した（捨てるのは，削除か復元の時だけ．フォルダも「Folder deleted on another Mac」で知らせる．長い題名の通知で OK が画面の外に出る問題も直した）．確認中: 中継 191 件と Swift の全試験．残る点（直さない）: 復元を受信する前に短く直した編集も，通知付きで捨てられる．長い URL の通知が残る間，保存が 1 件で 24 ms 重くなる

2026-12-26: 中継 191 件（188 件は debug，時間切れの 3 件は release で流し直し）と Swift の全試験が合格し，develop に統合した

2026-12-26: VM で，保留になった後の通知と OK は合格．開いているタブでは 2 枚になる不具合が 1 回出たので，別の task で調べる
<!-- SECTION:NOTES:END -->
