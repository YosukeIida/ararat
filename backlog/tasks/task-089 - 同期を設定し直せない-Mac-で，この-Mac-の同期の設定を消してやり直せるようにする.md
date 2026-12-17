---
id: TASK-089
title: 同期を設定し直せない Mac で，この Mac の同期の設定を消してやり直せるようにする
status: In Progress
assignee: []
created_date: '2026-12-17T18:57:59Z'
updated_date: '2026-12-17T21:44:37Z'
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
- [ ] #1 操作は，Restore sync が断られたときと，行き止まりと判定できたときだけ出る
- [ ] #2 消えるのはこの Mac の同期の鍵と設定だけで，タブと未送信の編集が残る
- [ ] #3 旧い名前で残った鍵も同時に消える
- [ ] #4 グループに最初の Mac しかいない場合，そのグループが使えなくなると確認に書かれる
- [ ] #5 消した後，グループの作成と参加を最後まで進められる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
文言と場所の案を design に送った（orch-to-design-forget-33.md．元の案は syncforget-1.md の B）．返事まで作らない．

design が文言と場所を認めた．t1t2 が作り始める（syncforget-implementation-2.md）．

文言を 1 か所直した: 最初の公開が終わらなかったグループも，復旧フレーズで入った別の Mac が完了させる経路が core にあるので，「もう使えない」と言い切らず，この Mac しかいない場合はと条件を付ける．台数は調べない．

t1t2 の結果（syncforget-2.md，snapshot edbbc72f，TASK-088 の上に載せた）: 席の core 904 件，FFI 160 件，Swift 1,367 件が成功．データベースに sync_reset を足し，版は 9 のまま．審査待ち（syncforget-review-1.md）．

審査（syncforget-review-1.md）: 必須の修正が 1 件．外された後にグループがまた変わると，ボタンが出ない．鍵が途中で替わったときに止まる件，確認の間隔，見出しとあわせて t1t4 が直す（syncforget-implementation-2-1.md）．鍵やタブを誤って消す経路は見つからなかった．

審査の直しができた（syncforget-3.md）．最初の更新の完成版 f22c669e（35 commit，7836c371 の上）に入れた．私の全試験と最後の審査（update1-review-1.md）が残る．
<!-- SECTION:NOTES:END -->
