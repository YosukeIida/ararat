---
id: TASK-089
title: 同期を設定し直せない Mac で，この Mac の同期の設定を消してやり直せるようにする
status: Done
assignee: []
created_date: '2026-12-17T18:57:59Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: high
ordinal: 95000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-081 の審査で見つかった行き止まり（syncagain-review-1.md）．Restore sync が出るが断られ，資格情報が残っているので作成と参加も断られる．起きる場合: 1. グループを作った Mac で，最初の公開が終わる前に，同期を始める前のデータベースに戻したか，Keychain に書いてからデータベースに書くまでの一瞬に落ちた．2. グループから外された Mac に，同期を始める前のデータベースを戻した．design の決定（deadend-32，2026-12-18）: Stable の条件にせず，Stable の後の最初のタスクの 1 つにする．文言と場所の案は，作る前に design に送る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 操作は，Restore sync が断られたときと，行き止まりと判定できたときだけ出る
- [x] #2 消えるのはこの Mac の同期の鍵と設定だけで，タブと未送信の編集が残る
- [x] #3 旧い名前で残った鍵も同時に消える
- [x] #4 グループに最初の Mac しかいない場合，そのグループが使えなくなると確認に書かれる
- [x] #5 消した後，グループの作成と参加を最後まで進められる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
文言と場所の案を design に送った（orch-to-design-forget-33.md．元の案は syncforget-1.md の B）．返事まで作らない．

design が文言と場所を認めた．t1t2 が作り始める（syncforget-implementation-2.md）．

文言を 1 か所直した: 最初の公開が終わらなかったグループも，復旧フレーズで入った別の Mac が完了させる経路が core にあるので，「もう使えない」と言い切らず，この Mac しかいない場合はと条件を付ける．台数は調べない．

t1t2 の結果（syncforget-2.md，snapshot edbbc72f，TASK-088 の上に載せた）: 席の core 904 件，FFI 160 件，Swift 1,367 件が成功．データベースに sync_reset を足し，版は 9 のまま．審査待ち（syncforget-review-1.md）．

審査（syncforget-review-1.md）: 必須の修正が 1 件．外された後にグループがまた変わると，ボタンが出ない．鍵が途中で替わったときに止まる件，確認の間隔，見出しとあわせて t1t4 が直す（syncforget-implementation-2-1.md）．鍵やタブを誤って消す経路は見つからなかった．

審査の直しができた（syncforget-3.md）．最初の更新の完成版 f22c669e（35 commit，7836c371 の上）に入れた．私の全試験と最後の審査（update1-review-1.md）が残る．

最初の更新の最後の審査（update1-review-1.md，f22c669e）: 必須なし．鍵が替わったときは新しいグループの鍵を何も消さずに進むことを試験で確かめた．乱数の試験と orchestrator の全試験は，design の VM の確認の後に行う．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）で合格: DB を同期の前に戻して外された Mac に「Sync can’t continue on this Mac」，removed の本文，Reset Sync on This Mac… が出て，確定すると同期の鍵が消え，ローカルのタブは残り，参加し直せた．気づき 2 件: Escape で確認が閉じない．DB を戻さずに外された直後の Mac にはリセットが出ず，見出しが「This Mac was restored and can’t send edits yet」のまま（いちばん多い場面）．t1t2 が直す（removedmac-implementation-1.md）．

外された Mac の直し（removedmac-1.md，f22c669e に 2 本）: 署名済み名簿で削除を確かめた後にリセットを出す．前は sync_fence があると復元した書き手とみなし，5 分後も出なかった．Escape で確認が閉じる．Core と FFI 1,090 件，Swift 1,365 件が成功．審査は removedmac-review-1.md．

外された Mac の直しの審査（removedmac-review-1.md）: 必須 2 件．送信待ちの行が残る外された Mac は can_reset に拒まれリセットが出ない．Core が拒む外された Mac（復元と重なる，交換された元の Mac，中継に届かない）が Sync interrupted になる．Core の削除の検証は十分．t1t2 が直す（removedmac-implementation-2.md）．

2 回目の直し（removedmac-1 の 03，04）: 送信待ちの変更を残したまま外された Mac もリセットでき，拒まれたときと通信の失敗では復元の表示に戻って 300 秒後に確かめ直す．入力欄から開いた実際のシートで Escape が効く．Core と FFI 1,090 件，Swift 1,366 件が成功．審査を待つ．

外された Mac の 2 回目の審査（removedmac-review-2.md）: 受け入れ可．SwiftUI の .sheet で出す実際の確認画面での Escape は，試験が NSWindow.beginSheet までなので，VM の手順 3 で確かめる．088 の直しと合わせて merge/first-update に足す．

直しを merge/first-update に足した（854a7507，f22c669e の上の 8 commit）．orchestrator の全試験が成功: core と FFI 1,091 件，Swift 415 件と 953 件，XCTest 8 件，失敗 0．design の VM を待つ（orch-to-design-update1-42.md）．

design の VM（854a7507 を merge した db0e9142，new2）で合格: DB を戻さずに外された C3 に，ボタンを押さずに removed の見出しと本文と Reset Sync on This Mac… が出て，再起動しても同じ．確認は Escape，Return，Cancel で閉じた．確定で Sync is off，ローカルのタブは残り，参加し直せた．送信待ち 3 件のまま外された Mac にも出て，確定後もタブは残った．残る Mac の DB だけを古くすると今までどおり restored の表示．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．条件 3 は LegacyCleanupTests の SyncResetKeys の試験，条件 4 は syncforget-3.md の確認文（This is the only Mac in the group…）と審査で確かめた．
<!-- SECTION:NOTES:END -->
