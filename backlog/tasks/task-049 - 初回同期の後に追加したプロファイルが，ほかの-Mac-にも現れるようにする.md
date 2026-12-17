---
id: TASK-049
title: 初回同期の後に追加したプロファイルが，ほかの Mac にも現れるようにする
status: Done
assignee: []
created_date: '2026-12-16T16:31:40Z'
updated_date: '2026-12-17T05:00:36Z'
labels: []
dependencies:
  - TASK-045
type: bug
ordinal: 55000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
design が VM で見つけた（syncfirst-design-3.md，039 + 044 + 040 の統合版 e0de9465，macOS 27.2.1，手元の中継）．A と B を同期した後，A で 2 つ目のプロファイルを含む Arc のデータを取り込むと，Default の space は B に届くが，新しいプロファイルとその space は届かない．約 4 分待っても現れず，B は「Independently verified」，送信待ち 0 件と表示する．足りないことも，加える方法も，オーナーに示されない．原因の見込み（コードを読んだだけ）: 共有プロファイルにこの Mac のディレクトリを割り当てる処理が，初回同期の経路（initial_publish.rs）にしかない．再起動で直るか，914b528e でも起きるかは未確認．同期を案内する Stable の条件とする．分析を先に行い，実装は TASK-045 のディレクトリを用意する処理の後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 修正前に失敗する core の試験で原因が確かめられ，そのプロファイルを参照するタブ，規則，移動がどうなるかが示されている
- [x] #2 同期中に届いた新しいプロファイルに，空のディレクトリが自動で用意され，その space とタブが表示される．サインインは Mac ごとのままである
- [x] #3 ディレクトリを作れないときと，途中で再起動したときの動作が決まり，試験がある
- [x] #4 割り当てる前に削除されたプロファイルには，何も作られない
- [x] #5 2 台が同期した後に同じ Arc のデータを両方で取り込んでも，タブと space は失われず，2 台の表示が一致し，新しいタブと送信が続く
- [x] #6 ディレクトリを作れない間は受信を反映せず，自動で再試行し，設定の Sync に理由と Retry を出し，Independently verified と表示しない
- [x] #7 同期中は，Arc の取り込み画面の Workspace の横に，1 台だけで取り込むよう案内する 1 行が出る．同期していないときは出ない
- [x] #8 タブのプロファイルが変わると，開いていたページは古いアカウントのまま残らず，選んだときに新しいプロファイルで読み込まれる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
VM では，B に一度も表示されなかったプロファイルを A で消すと，そのタブは B のアーカイブに出て復元できた（sync-merged-design-1.md）．B の再起動で現れるかは design が確かめている．

VM（e0de9465）で B を 2 回再起動し，それぞれ 75 秒以上待っても現れなかった．A の送信待ちは空で，B の profile_binding は Default だけだった．B が新しい記録を受け取っていたかは直接確かめていない．分析の試験で確かめる（addedprofile-design-1.md）．

分析を始めた（addedprofile-implementation-2-1.md，branch は fix/sync-added-profile）．

原因を core の試験で確かめた（addedprofile-1.md）．B は記録を受け取って検証するが，ディレクトリの割り当てが初回同期にしかない．914b528e でも同じ．関係のない space でタブを作れない，規則が欠けてリンクの行き先が変わる，という影響もある．design に 4 点の判断を頼んだ（orch-to-design-addedprofile-1.md）．

design の判断（addedprofile-design-2.md）．同じ名前でも結び付けず，新しいプロファイルを作る．作れないときはその回の受信を反映しない．待つ間のリンクには何も加えない．落ちたら新しい名前で作り直す．割り当てと記録は，通常の受信，復旧，再参加のどれでも 1 つの transaction で書く．実装は TASK-045 の commit の後に行う（指示書は addedprofile-implementation-2-2.md）．

実装ができた（addedprofile-2.md，未コミット，未審査）．両方で同じ Arc のデータを取り込む試験だけが失敗する．同じ ID を両方が別の値で作ると編集を止める，という前からの動作が原因で，TASK-041 で直る見込み．取り込んで確かめる．

design の判断（addedprofile-design-3.md）．両方で同じ Arc を取り込むと先に送った Mac の 2 つ目のプロファイルの space が，サインインのない新しいプロファイルに移ることは，既知の制限として受け入れる．merge は TASK-041 の後で，そのとき失敗中の試験が通ること．

2 回目の修正が届いた（addedprofile-3.md，snapshot 515e679e）．同じ Arc の取り込みの試験は，TASK-041 の上で両方の送信順とも通った．古いアカウントのページを確実に閉じるため，エンジンに discardProfileTab を足した．VM の前にエンジンのビルドが要る．

design がエンジンの変更を受け入れた（addedprofile-design-4.md）．未送信のフォームが失われることは commit log に書く．審査の approve の後に design がエンジンをビルドし，この task を含む次の release の前に，新しいエンジンで VM の全検査を行う．ほかにエンジンの変更があれば 1 回のビルドにまとめる．

1 回目の審査は要修正 1 件（addedprofile-review-1.md）．閉じる確認を出しているページは，プロファイルが変わっても閉じられず，元のアカウントのまま残り，そのウィンドウのエンジンの通知がすべて拒否される．指示は addedprofile-implementation-2-4.md で，TASK-046 の直しの後に t1t4 に渡す．

t1t4 が要修正の修正を始めた．

3 回目の修正が届いた（addedprofile-4.md，snapshot 7abcf22c）．エンジンの discardProfileTab は，ウィンドウの間を移動中のページも閉じる形に変わった．狭い範囲の審査を待つ（addedprofile-review-2.md）．エンジンのビルドを待たせているので，TASK-051 の確認の次に行う．

2 回目の審査は要修正 1 件（addedprofile-review-2.md）．初回同期の承認で，アカウントの変わらないページまで閉じる．エンジンの変更は審査を通った．指示は addedprofile-implementation-1.md で，TASK-041 の報告の後に t1t2 に渡す．

最後の要修正の修正は，先に空いた t1t4 が始めた（addedprofile-implementation-2-5.md）．

最後の要修正の修正が届いた（addedprofile-5.md，snapshot c66be672）．狭い範囲の確認を待つ（addedprofile-review-3.md）．

3 回目の審査で承認（addedprofile-review-3.md，snapshot c66be672）．TASK-041 と 051 が develop に入った後に載せ替え，全件の試験をして commit する．前からある別の不具合は TASK-061 に分けた．

t1t4 が TASK-061 と一緒に，承認された TASK-041（0c5b471d）の上への載せ替えを始めた（worktree addedprofilemerge，addedprofile-implementation-2-6.md）．

TASK-061 と一緒に origin/fix/sync-added-profile に push した（36b894c5）．design の取り込みと VM の確認を待つ．

develop に取り込まれた（merge 1f73d093，engine e9b1bef3）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の確認に通った（addedprofile-design-6.md）．未確認: ウィンドウの移動，Peek，Picture in Picture，ダウンロードの最中，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
