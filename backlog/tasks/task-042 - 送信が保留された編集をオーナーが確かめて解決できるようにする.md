---
id: TASK-042
title: 送信が保留された編集をオーナーが確かめて解決できるようにする
status: Done
assignee: []
created_date: '2026-12-16T10:14:09Z'
updated_date: '2026-12-17T07:56:51Z'
labels: []
dependencies:
  - TASK-041
type: bug
ordinal: 48000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
送信待ちの行が不正な参照や 1 MiB の上限超過で送れないとき，設定の同期の画面には件数とエラーが出るが，どの項目かは分からず，解決する操作もない．後続の送信も止まる．編集は手元に残る．TASK-040 の 2 回目のレビューで見つかった．
同期を案内する Stable の条件とする．design が条件から外すのは，アプリでできる編集ではこの状態にならないと TASK-041 の分析が示した場合だけである．上限超過は TASK-041 の原因とは別なので，通常の編集（とても長い URL やタイトルのタブなど）で 1 MiB を超えうるかを分けて判断する．
TASK-041 の分析が出るまで実装を始めない．仕様は syncstall-design-2.md の 2 節．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 保留されている項目とその理由を，オーナーが画面で確かめられる
- [x] #2 オーナーが保留を解決でき，知らないうちに編集が失われない
- [x] #3 保留の行を越えて無関係な後の編集を送ってよいかが，sync-protocol.md に基づいて決まり，結果が文書と一致する
- [x] #4 不正な参照と上限超過のそれぞれに，保留から解決までのテストがある
- [x] #5 Today のクリア，space の削除，Arc の取り込みなどの大きな操作が 1 MiB 以下の行に分かれ，途中まで届いた状態も別の Mac で有効である
- [x] #6 上限を超えた 1 項目が無関係な編集を止めず，短くすると送れる
- [x] #7 編集が送れずに残っている間，設定に Independently verified と表示しない
- [x] #8 送信が自動で再試行される間（オフライン，回数制限など）は，見出しが Waiting to send になり，件数と理由がふつうの色の文で出る
- [x] #9 拒否されたとき，または接続できているのに同じ編集が何度も送れないときは，見出しが Sending stopped になり，件数とオーナーにできることが出る
- [x] #10 新しい版が必要な編集があるときは，ほかの編集は送られ続けることを含む文が出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Stable の条件のままとする（syncstall-design-3.md）．Today のクリアは 2,000 タブで送れ，2,100 タブで 1 MiB を超えた（syncstall-1.md の 9 節）．

TASK-040 は参照待ちの編集を保留しない形になったので，この task の対象は上限を超えた行と，新しい schema による blocked の行である．

TASK-041 の設定画面の表示をこの task に移した（syncstall-design-4.md）．TASK-041 の後，保留されるのは新しい schema の記録への編集だけになる．

実装を始めた（syncheld-implementation-2-1.md，branch は fix/sync-held-edits，TASK-049 の snapshot 515e679e の上）．

大きすぎる 1 件の扱いと設定の表示ができた（syncheld-1.md，未コミット，未審査）．大きな操作は，互いに依存しない項目の間だけで切り，分割とその中のタブは同じ行に置く形で続ける（syncheld-implementation-2-2.md）．記録の形は変えない．

design の判断（syncheld-design-1.md）．分割の方法と「Some edits not sent」に同意．Independently verified は Up to date に変え，待ちも保留もなく，最後の確認が成功したときだけ出す．画面の relay は sync server に変える．拒否の文は認可の拒否だけに使う．

2 回目の修正が届いた（syncheld-2.md，snapshot 18974a33）．大きな操作は署名の直前に分ける．Arc の再取り込みで，約 2,400 以上のタブがある space のプロファイルが変わるときだけは分けられず，全体が残る．既知の制限にするかを design に尋ねた（orch-to-design-syncheld-2.md）．審査待ち（syncheld-review-1.md）．

design の判断（syncheld-design-2.md と，その後の訂正）．約 2,400 以上のタブがある space のプロファイルを Arc の再取り込みで変える場合は，既知の制限として sync-protocol.md に書く．画面の文は今のままにし，タブを移すと送られることをテストに残す．追加の案はどれも今は作らない．

tests/sync_batches.rs は debug ビルドで 34 分たっても終わらない．3 回目の指示（syncheld-implementation-2-3.md）で，約 1 分で終わる形に直す．

3 回目の修正が届いた（syncheld-3.md，snapshot 64179126）．プロファイルが変わった後は，タブを移しても送れないので，画面の文を理由だけに変え，制限を sync-protocol.md に書いた．審査待ち（syncheld-review-1.md）．

design の判断（syncheld-design-3.md）．プロファイルの変更が大きすぎる取り込みは，始める前に止める．小さい変更で済まない場合は，作る前に design に知らせ，この task はこれなしで進める．指示は syncheld-implementation-2-4.md で，t1t4 が TASK-046 の分析を終えてから渡す．審査はその後にする．

取り込み前の判定は 5〜6 ファイルの変更になるため作らず，その AC を外した（syncheld-4.md）．この task は 64179126 で審査に進む．同期中はプロファイルの変更を伴う取り込みを始めない，という簡単な規則を design に勧めた（orch-to-design-syncheld-4.md）．

design が簡単な規則に同意した（syncheld-design-4.md）．TASK-056 として分けた．

t1t3 が審査を始めた（syncheld-review-1.md，TASK-056 も含む）．

1 回目の審査は要修正 4 件（syncheld-review-1.md）．分割の順番が崩れて送信が止まる場合が 2 つ，古い版で止まっていた Mac が更新しても動かない，普通の待ちの間に「Sending stopped」が出る．指示は syncheld-implementation-2-9.md で，TASK-059 の直しの後に t1t4 に渡す．

t1t4 が要修正 4 件の修正を始めた．

要修正 4 件と小さい指摘の修正が届いた（syncheld-6.md，snapshot 918a4de2）．TASK-056 の追加と一緒に審査する．

TASK-041 の審査の条件: 未送信のタブが 2,000 件を超え，別の Mac が唯一のスペースを削除した後に新しいスペースを作ると送信が止まる．このタスクで解消することを確かめて Stable の前に入れる．載せ替えでは，置き直しの追加を hold_large の前に置く（data/syncstall-review-3/task042-trial-merge.patch）．この場面の試験も加える．

t1t4 が TASK-049 と 061（36b894c5）の上への載せ替えを始めた（worktree syncheldmerge，syncheldmerge-implementation-2-1.md）．2 回目の審査は載せ替えた後のコードで行う．

042，056，046 を develop と TASK-049・061 の上（36b894c5）に載せ替えた（syncheldmerge-1.md）．全テストを確認中で，2 回目の審査を待っている．

2 回目の審査: 必須の修正 1 件（動かしていないフォルダを挟むと分割の順番が崩れ，送信が止まる）．t1t4 が直している（syncheldmerge-implementation-2-2.md）．

審査と design の指摘を t1t4 が直した（syncheldmerge-1.md の Round 2，042・056・046 の snapshot は 7f19ad9a・34dd8ab2・a8b4dbe9）．t1t3 が差分を確認中で，全試験も走らせている．

審査で承認され，全試験が通った．b638e350（origin/fix/sync-held）を design に渡した．取り込みと VM の確認を待っている．

develop に取り込まれた（merge d448e442）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の確認に通った（held-design-1.md）．未確認: VoiceOver，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
