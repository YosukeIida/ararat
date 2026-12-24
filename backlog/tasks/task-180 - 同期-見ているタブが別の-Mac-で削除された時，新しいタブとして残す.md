---
id: TASK-180
title: '同期: 見ているタブが別の Mac で削除された時，新しいタブとして残す'
status: Done
assignee: []
created_date: '2026-12-24T04:02:13Z'
updated_date: '2026-12-24T08:52:54Z'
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
- [x] #1 Clear Archive と行の Delete の両方で，B が見ていたタブが新しい ID で残り，未送信の名前と URL も残る
- [x] #2 スプリットのフォーカス中のペインも残る
- [x] #3 再受信，途中の再起動，2 つのウィンドウでの選択でも，作られるのは 1 つだけ
- [x] #4 選択していないタブは作り直さない
- [x] #5 実画面で 2 台の経路を確認する
- [x] #6 別の Mac の Archive を受けると，DB の選択も外れる
- [x] #7 置き場所の Space が無い時は，タイトルと URL の付いた通知が 1 件出て，Space を作った後に開ける
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（551，552）: 受信の反映（replica.rs の activate）と同じ取引で行う．ページは URL を開き直し，戻ると進むは空になる．初めての参加，参加し直し，復旧，写しの置き換えでは作り直さない．Space が無い時の保留の表は作らず，今の通知を使う（DB の形を変えないため）．

2026-12-24: develop 47399bee に統合．試験は split_test::open_page の 38 件（9 件が npm の一覧から漏れていたので足した）．残りは 5（実画面で 2 台）．

2026-12-24: 実画面で確認した（macOS 27 の VM，gate025 のアプリ 2 つと手元の中継）．B で表示中のタブを A が Archive → Clear Archive で削除．B に同じページの新しい ID のタブが選択されたまま残り，A にも届いた．行の Delete と未送信の名前は実画面では未確認（自動試験で確認済み）．
<!-- SECTION:NOTES:END -->
