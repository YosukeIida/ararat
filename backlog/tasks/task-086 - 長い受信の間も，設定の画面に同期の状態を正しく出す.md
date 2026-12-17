---
id: TASK-086
title: 長い受信の間も，設定の画面に同期の状態を正しく出す
status: Done
assignee: []
created_date: '2026-12-17T17:39:07Z'
updated_date: '2026-12-17T21:47:32Z'
labels: []
dependencies: []
priority: high
ordinal: 92000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期の 1 回分（受信，再生，checkpoint）は WorkspaceSync の直列キューの上で終わるまで戻らず，画面への知らせもその後に回る．そのため，長い受信の間に Settings › Sync を開くと，既定の Sync is off が出る見込みである．前から開いていた画面は，始まる前の表示のまま変わらない（34978b44 の読解．orch-to-design-status-27.md）．編集は失われない．Stable の前に入れる案を design に出した．進み具合の件数と残り時間は TASK-077 で作る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 受信が長く続く間に設定を開いても，同期が有効と分かり，Sync is off と設定の案内が出ない
- [x] #2 その間の送信待ちの件数が，編集するたびに更新される
- [x] #3 その間に行えない操作は押せない
- [x] #4 状態が分からない間は Checking… と出し，設定のボタンは同期が無効と確かめられるまで出ない
- [x] #5 表示が，同期のロックやデータベースを待たない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の決定（2026-12-18）: Stable の条件に足す．固定は待たせず，別の差分で入れる．同期中に Sync is off と出ると，オーナーが別のグループを作りかねないため．受信中の知らせは 3 秒から．VM では 2 万件の最初の同期で design が見る．t1t4 が実装中（syncstatus-implementation-2-1.md）．

t1t4 が，長い受信の間に Sync is off が出ることを試験で再現し，直した（syncstatus-1.md，snapshot 807ba332）．私の確認で 4 点を戻した（syncstatus-implementation-2-2.md）: ふつうの短い受信でも画面が無効になりクリックが捨てられる，Checking… のまま進めない場合が無いか，無効の間の読み取りとコピー，最初の公開と参加の途中の表示．

2 回目の直しができた（syncstatus-1.md の Round 2，snapshot ff5d8836，34978b44 の上の 2 commit）．席の Swift 1,351 件が成功．審査は syncstatus-review-1.md，私の側の試験は実行中．

845b901f で私の側の Swift の全試験が成功（1,343 件と XCTest 8 件，失敗 0）．審査を待つ．

審査（syncstatus-review-1.md）: 元の不具合は直っている．必須 3 件と小さい 3 件を t1t4 が直す（syncstatus-implementation-2-3.md）．1: 別の通知で送信待ちの件数が古い値に戻る．2: 編集のたびに件数の行が消えて見出しが変わる．3: 復旧の手続きが期限切れになった理由が 5 秒以内に消える．

3 回目の直し（d251bb66，845b901f の上の 2 commit）で審査の 6 件を直した．席の Swift 1,356 件が成功．再審査は syncstatus-review-2.md，私の側の全試験は実行中．

再審査が通った（syncstatus-review-1.md の Round 2）．origin/fix/sync-status の d251bb66 を push し，design に渡した．残る小さい 3 点（読み直しが遅い間の古い件数，取り消したペアリングのエラー，端末の交換の後の前の件数）は Stable の後に直す．

d251bb66 で私の側の Swift の全試験も成功（1,348 件と XCTest 8 件，失敗 0）．design の統合と VM を待つ．

design の VM（2 万件，2026-12-18）: 公開側は合格（9 秒から First sync，開き直しても Sync is off と設定の案内は出ない）．参加側は有効化の後に Waiting to send，18 秒から First sync，39 秒で Up to date となり，Sync is off は出なかった．Receiving edits… と途中での開き直しは，先に終わったので未確認．091 の VM のとき，参加済みの Mac を長く離して大量に受信させて見る．それまで未完了とする．

design が develop に統合した（8df44d0d，2026-12-18）．VM で合格: Receiving edits… が出て，受信中に開き直しても Sync is off は出ない．
<!-- SECTION:NOTES:END -->
