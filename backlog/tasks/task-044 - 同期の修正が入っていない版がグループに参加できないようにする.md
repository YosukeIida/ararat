---
id: TASK-044
title: 同期の修正が入っていない版がグループに参加できないようにする
status: Done
assignee: []
created_date: '2026-12-16T10:46:16Z'
updated_date: '2026-12-16T16:39:18Z'
labels: []
dependencies: []
type: bug
ordinal: 50000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-041 は検証の条件を緩めるので，修正前の版の Mac がグループに入ると受信が止まる．いまの参加の経路には，アプリの版の確認がない．本番にグループはなく，移行は要らない．
参加の経路ごとに，クライアントだけが使う domain label（例: ararat-sync/v1/pair と ararat-sync/v1/capsule）を変える．版の交渉は加えない．中継が label に依存しないことを確かめる．中継の変更や再 deploy が要るなら，止めて design に知らせる．仕様は syncstall-design-3.md．同期を案内する Stable の条件とし，TASK-041 と同じ release に入れる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 914b528e の版は，ペアリングでも復旧フレーズでも，参加が認められる前に失敗し，エラーが表示される
- [x] #2 新しい版も，古い版に対して同じように失敗する
- [x] #3 中継が変えた label に依存しないことが示されている
- [x] #4 golden vectors と sync-protocol.md の両言語版が更新されている
- [x] #5 参加側と招待した側に，版の違いを疑える文が表示される．打ち間違えた復旧フレーズには今の文が出る
- [x] #6 招待した側の文は同期の成功では消えず，新しい招待か端末の参加で消え，招待が使われたときは出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-040 と同じ release に入れる．どちらか一方だけを Preview や Stable に入れない（syncedits-design-3.md）．branch は fix/sync-join-gate．

label の変更はできた（syncgate-1.md，未コミット）．表示する文 3 つもこの task で直す（syncgate-design-1.md）．参加した Mac を変更前の版に戻す場合は防がず，戻さないことを protocol に書く．design は release の前に，914b528e の実際のアプリとの組み合わせを VM で確かめる．

fix/sync-join-gate の 4242eeb0 に commit した．審査は approve（syncgate-review-1.md）．TASK-039 の branch を取り込んである．AC は手元の中継と検査で確かめた．実際のアプリの窓と VM は design が確かめる（syncgate-vm-steps.md）．

design の VM 検査は合格（4242eeb0 と 914b528e のアプリ，macOS 27.2.1，手元の中継，syncgate-design-2.md）．両方の向きで参加できず，6 つの文は手順書の表と一致した．同じ版どうしの対照はペアリングできた．macOS 26，本番の中継，対照での初回同期の承認は確かめていない．

develop の e0de9465 に merge され，origin/develop にも入った．統合版の試験（design の実行）: core と FFI 681 件成功，Swift Testing 1,283 件と XCTest 8 件成功． TASK-040 と同じ merge で develop に入った．未検証: macOS 26，本番の中継．
<!-- SECTION:NOTES:END -->
