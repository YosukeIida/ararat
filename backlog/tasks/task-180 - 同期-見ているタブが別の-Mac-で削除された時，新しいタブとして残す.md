---
id: TASK-180
title: '同期: 見ているタブが別の Mac で削除された時，新しいタブとして残す'
status: To Do
assignee: []
created_date: '2026-12-24T04:02:13Z'
labels: []
dependencies: []
priority: high
ordinal: 186000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
B で開いて選択中のタブを，A が Archive に入れて Clear Archive か Delete で完全に削除すると，同期の後に B のページと未送信の名前が知らせなしに消える．docs/sync-protocol.md は新しい ID で残すと定めているが，v2 に処理が無い（旧方式は store.rs の restore_selected）．t1vd が db7b5aa4 で再現．Preview の前に直す（決定 548）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Clear Archive と行の Delete の両方で，B が見ていたタブが新しい ID で残り，未送信の名前と URL も残る
- [ ] #2 スプリットのフォーカス中のペインも残る
- [ ] #3 再受信，途中の再起動，2 つのウィンドウでの選択でも，作られるのは 1 つだけ
- [ ] #4 選択していないタブは作り直さない
- [ ] #5 実画面で 2 台の経路を確認する
<!-- AC:END -->
