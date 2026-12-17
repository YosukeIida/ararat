---
id: TASK-053
title: 同期する記録の形を Stable の前に確定し，アーカイブの日時を保つ
status: Done
assignee: []
created_date: '2026-12-16T18:27:14Z'
updated_date: '2026-12-17T21:47:31Z'
labels: []
dependencies:
  - TASK-041
  - TASK-045
  - TASK-049
  - TASK-051
type: enhancement
ordinal: 59000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期する記録にアーカイブした日時の欄がなく，受け取った Mac では同期した日時に置き換わる（synclocal-2.md，core の試験）．グループがまだない今なら，記録の形の変更は参加の label を 1 回変えるだけで済み，後からでは移行が要る．そこで，足りない項目をまとめて調べ，変更を 1 回で済ませてから，Stable 用に形を固定する（synclocal-design-2.md）．同期を案内する Stable の条件とする．分析を先に行い，足す項目は design が決める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 手元の記録の全ての項目について，同期で失われるか置き換わるものと，オーナーがもう 1 台で気づくことが一覧になり，足すか残すかを design が決めている
- [x] #2 検証や記録の形を変えないために受け入れた既知の制限（space のないプロファイルの，アーカイブの分割など）も，その一覧で判断されている
- [x] #3 アーカイブの日時は，アーカイブした Mac が決め，受け取った側でそのまま表示される．復元や再度のアーカイブで新しくなる
- [x] #4 2 台のアーカイブが同じ順に並び，未来の日時の項目も一番上に表示される
- [x] #5 参加の label，golden vectors，sync-protocol.md の両言語版が更新され，前の版は参加の前に断られる
- [x] #6 期限で自動的にアーカイブされたタブの日時が，最後の活動と期限から計算され，2 台で同じになる
- [x] #7 space を失ったアーカイブの分割が，分割のまま同期され，まとめて復元できる．検証が新しく認めるのは，同じプロファイルの，親のないアーカイブ済みの項目で終わる経路だけである
- [x] #8 欄を足して同期を忘れると失敗する比較の試験が repo にある
- [x] #9 後から欄を足すときは別の種類の記録を使うという規則と，その限界が sync-protocol.md に書かれている
- [x] #10 前の版のデータベースは，版 9 への更新と同じトランザクションで同期の設定だけが消え，タブ，アーカイブ，名前などは全部残り，新しくグループを作るか参加できる．Stable の後の更新は同期を消さない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
分析を始めた（syncrecord-implementation-2-1.md，branch は feat/sync-record-fields）．

分析が届いた（syncrecord-1.md）．足す欄はアーカイブの日時だけでよい．自動アーカイブの日時の計算と，space を失った分割をまとめて送る検証の変更も勧めた．design の判断待ち（orch-to-design-syncrecord-1.md）．

design の判断（syncrecord-design-1.md）．5 点とも勧めた案．初回同期で同じ項目が両方でアーカイブ済みのとき，日時の違いは尋ねず，遅いほうを使う．表示する日時は競合の勝ち負けに使わない．検証の変更に，審査 2 回の後も must-fix が残ったら外し，TASK-051 の制限を残して日時だけ進め，design に知らせる．label は pair-3 と capsule-3．全ての部分をまとめて merge し，間に Preview も Stable も出さない．この後，記録の形は固定する．

実装は TASK-057 の分析が終わってから始める．記録の形を変える必要が出る場合があるため（syncstall-design-5.md）．

形式の凍結は，TASK-057 の 2 回目の分析に design が答えるまで待つ．署名のラベルの変更は TASK-057 と一緒に 1 回で行う（signedloss-design-1.md）．

TASK-057 と 1 つの変更として，TASK-059 の後に実装する（signedloss-design-2.md）．

t1t4 が，TASK-057 と合わせた実装前の短い設計を書き始めた（syncrecord-implementation-2-2.md）．

TASK-057 と合わせた設計が届いた（syncrecord-2.md）．design の答えを待つ（orch-to-design-syncrecord-2.md）．

design が TASK-057 と合わせた設計を承認した（syncrecord-design-2.md）．守ること: 送る側も受け取る側と同じ検査を署名の前に行う．行とキーの変換は 1 か所に置く．名前のないタブも item_title を書き，大きさを測る．設定のリセットは，既定と違うキーだけを消す．commit は 2 つに分け，先にキーの分割（検査は変えず 300 万件で比べる），次にスペースのない分割と archived_at を入れ，ラベルは後の方で 1 回だけ変える．TASK-059 の merge の後に始める．

design の条件（syncstall-design-7.md）: 編集の時刻は記録に加えない．その代わり，既知の記録に未知の欄があっても，その Mac が欄を保ち，その Mac での編集，checkpoint，初回の同期の後も残ることを試験で示す．これがなければ固定を承認しない．

データベースの版を変えるなら 9 を使い，Preview を出した後に 8 の意味を変えない（checkpoint-design-3.md）．

design の決定（freeze-design-1.md）: 既知の記録は厳しく検査し，後から足す欄は ext_item_，ext_space_，ext_rule_ のキーにする．未知の欄を保つという前の条件は取り下げ．固定の条件: ext_ を知らない Mac が，そのキーを 1 バイトも変えずに保つこと（編集，移動，アーカイブ，復元，checkpoint，初回同期，復旧，再登録，再起動，大きな変更の分割の後）．エラーに見せず，送受信を止めず，大きさに数え，削除された項目を戻さない．土台は t1t4 がまとめている syncstack．

design の決定（receive-design-9.md）: 形が変わるので，前の版の同期の状態は更新で消す．条件と試験は synckeys-implementation-2-1.md に入れた．

t1t4 が始めた（synckeys，まとめの branch の snapshot 3414b48f の上）．先に鍵を分ける部分 A だけを行い，報告してから部分 B（記録の形，ラベル，前の版の同期の消去）に進む．

部分 B を t1t4 が始めた（synckeys-implementation-2-2.md，b758f952 の上）．

部分 B が終わった（synckeys-1.md の Part B，snapshot 2724604f）．席の全試験が通った．TASK-070〜073 と合わせる作業（finalstack）を t1t4 に渡した．審査は部分 A の次．

design の決定（synckeys-design-2.md）: 検証の規則の変化を了承．約 2,800 件を超える持ち主の変更は，承認の前に知らせる．本番の中継にグループがないことを design が確かめた（2026-12-17，公開の直前にもう一度確かめる）．

審査の必須 2 件を直し，070〜073，057，053，リセット，ラベルを 5d6be59f の上の 18 commit にした（finalstack-1.md，966d875a）．2 回目の審査は finalstack-review-1.md．受信中のロックの時間（2 万件で約 0.65 秒）を前の版と比べている．

積み重ね 966d875a で私の側の全試験が成功: core と FFI 981 件，Swift 1,334 件と XCTest 8 件，失敗 0．063・072・073 の直しを加えた最終版でもう一度実行する．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

積み重ねの審査（finalstack-review-1.md）: 記録の形は可．固定の前に決める 2 件: 後の版の新しい command のショートカットで古い Mac の同期が止まる．schema 2 の記録を古い Mac で編集すると，後の編集も保存されない．design の判断を待つ（orch-to-design-final-22.md）．

design の決定（final-design-1.md）: 2 件とも Stable の条件．A: 知らない command のショートカットは形だけを検査し，保って無視する．B: 新しい版の記録への編集は送らずに保留し，手元に保存する．保留の行の形も固定する．更新後の選択の画面は後の版で作る．t1t4 が積み重ねに足す（finalstack-implementation-2-7.md）．

A（知らない command のショートカット）の直しができた（finalstack-1 の 29 と 30）．同じキーが 2 つの command に当たったときは，command 名の ASCII 辞書順で先の方が，どの Mac でも勝つ．古い版では，知らない勝者は表示せず，負けた方に競合を表示する．

design がショートカットの重なりの規則を変えた（final-design-2.md）: オーナーが割り当てたキーは既定より優先する．知らない command は判定に入れず，知っている command を動かす．名前の ASCII 順は，割り当て同士か既定同士だけに使う．

審査で見つけた小さい誤り: 削除と作り直しを 1 回で受け取り，作り直しに利用時刻が無いと，受信した Mac の手元にだけ古い last_selected が残る．共有の記録は同じで，形は変えずに直せる．画面に違いは出ないと審査が判断した．t1t4 が積み重ねに足す（finalstack-implementation-2-9.md）．

B（新しい版の記録への編集は手元に残して送らない）と last_selected の直しができた（finalstack-1 の 33〜36，802bbc9e）．審査は finalstack-review-3.md．

再審査の必須 1 件（finalstack-review-3.md）: 訪問だけの保留があるタブが，ほかの Mac の移動，アーカイブ，削除に追従しない．共有側が変わったら訪問だけの保留を外す形で t1t4 が直す（finalstack-implementation-2-10.md）．

design の決定: オーナーの編集で保留になったタブは，更新するまで手元の値のまま固定し，ほかの Mac の移動，アーカイブ，削除に追従しない．文書に明記し，試験で固定する．

再審査の必須 2: 保留がある Mac は，その記録が無い新しいグループの初回公開に入れない．直し方は design の判断待ち（orch-to-design-held-24.md）．

必須 2 の決定（design）: 案 3．グループに記録も削除の印も無ければ，今の手元の値を公開し，公開の確認の後に保留を終える．判断は検証済みの先頭まで受け取った後．削除の印があれば保留を残し，中のタブは親が消えた規則で公開する．

再審査の必須 2 件の直しができた（finalstack-1 の 37〜40，c69c62ef）．審査は finalstack-review-3.md の 7〜9．

再審査の必須 3: 初回公開の途中で 2 回目の確認をすると，公開した記録に保留が残り，後の編集が送られない．t1t4 が直す（finalstack-implementation-2-11.md）．積み重ねは develop（9895ca76）の上に載せ直した（ece12ad8）．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM（2026-12-18）: 版 7 と 8 のデータからの更新は合格．続けて新しいグループの確認中．

design の VM で合格: Archive の日時と順番が 2 台で一致した（258a4564 のビルド，macOS 27.2.1，2 台，2026-12-18，vmfinal-design-1.md）．

design が develop に統合した（8df44d0d，2026-12-18）．全試験と VM は合格．後から足す欄の規則は sync-protocol.md の ext_ の項，比較の試験は sync_catchup/record_fields.rs にある．
<!-- SECTION:NOTES:END -->
