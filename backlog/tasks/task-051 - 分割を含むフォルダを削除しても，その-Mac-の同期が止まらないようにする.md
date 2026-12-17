---
id: TASK-051
title: 分割を含むフォルダを削除しても，その Mac の同期が止まらないようにする
status: Done
assignee: []
created_date: '2026-12-16T17:44:39Z'
updated_date: '2026-12-17T01:04:27Z'
labels: []
dependencies: []
type: bug
ordinal: 57000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
分割を含むフォルダを削除すると，分割はアーカイブに移るが，その中のタブは表示中のまま残る．検証がこの状態を拒否するので，グループの作成も参加も失敗する（syncfirst-review-2.md，core の試験．68d8480b でも同じ）．同期中の Mac で削除したときに送信が止まるかは未確認．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 修正前に失敗する試験がある
- [ ] #2 分割を含むフォルダを削除した後も，グループの作成，参加，送信ができる
- [ ] #3 すでにこの状態の workspace も同期を始められる
- [ ] #4 分割とその中のタブは失われず，アーカイブから復元できる
- [ ] #5 タブの残る space を削除した後も，グループの作成と参加ができる
- [ ] #6 タブのある space を作って消すまでが 1 回の送信に入っても，参加済みの Mac の送信が止まらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
同期を案内する Stable の条件（syncfirst-design-7.md）．すでにこの状態の workspace は，オーナーが何もしなくても修正後に同期できること．

branch は fix/sync-local-tree（synclocal-implementation-2-1.md）．

フォルダの削除は直した（synclocal-1.md，未コミット，未審査）．プロファイルの最後の space を消した場合が残り，design に判断を頼んだ（orch-to-design-synclocal-1.md）．

design の判断（synclocal-design-1.md）．プロファイルに space が 1 つも残っていない場合だけ，同期するときに分割を解き，タブを 1 つずつアーカイブとして送る．検証は変えない．protocol に既知の制限として書く．AC の「分割とその中のタブは復元できる」は，この場合だけタブごとの復元になる．

フォルダだけでなく，タブの残る space を削除しただけでも，グループの作成と参加が失敗する（syncfirst-review-3.md，develop でも同じ）．この task で直す（synclocal-implementation-2-3.md）．

参加済みの Mac でも，タブのある space を 1 回の保存で作って消すと送信が失敗する（synclocal-2.md）．アーカイブの時刻は今の同期の形式では保てず，ほかのタブと同じ扱いにする．全体の扱いは design に尋ねた（orch-to-design-synclocal-2.md）．

2 回目の修正が届いた（synclocal-2.md）．審査待ち（synclocal-review-1.md）．

私の側の試験: core と FFI 698 件，Swift の全件が成功した．

1 回目の審査は要修正（synclocal-review-1.md）．2 台が同時に別々の space を削除すると，片方が送れなくなる．場所の変わっていない項目に触れない修正案があり，分割をほどく場面が減るため design の確認を待つ（orch-to-design-synclocal-3.md）．

design が修正案を採用した（synclocal-design-3.md）．場所の変わっていない項目は送り直さない．3 回目の指示は synclocal-implementation-2-3.md で，t1t4 が TASK-042 を終えてから渡す．

t1t4 が 3 回目の修正を始めた．

3 回目の修正が届いた（synclocal-3.md，snapshot 9640fb8e）．狭い範囲の審査を待つ（synclocal-review-2.md）．TASK-041 と合わせるときは，sync/store/rebase.rs に 1 か所の修正が要る（reports の隣の data/synclocal-3-merge-rebase.patch）．TASK-041 に入れるべきかを審査席が見る．

2 回目の審査は要修正 1 件（synclocal-review-2.md）．両方の Mac が同じ space を削除してから参加すると，動いていないタブについて質問が出て，分割の中のタブが 2 つずつになる．直しとテストを足せば，次の審査なしで承認になる．指示は synclocal-implementation-2-4.md で，TASK-045 を取り込んでから t1t4 に渡す．

t1t4 が最後の 1 件の修正を始めた．branch は TASK-045 の 6fd5f684 を取り込んだ（9cc3de86）．

4 回目の修正が届いた（synclocal-4.md，snapshot a179ff9e）．審査席の直しでは足りない 2 つの場合も直したので，短い確認をする（synclocal-review-3.md）．TASK-049 の審査の次に行う．

3 回目の審査は要修正 1 か所（synclocal-review-3.md）．この Mac だけで作った分割が，両方の Mac でスペースを削除した後の初回同期で，復元しても空になる．直しとテストを足せば，次の審査なしで承認になる．指示は synclocal-implementation-2-5.md で，先に空いた t1t4 に渡す．名前の出ない写しは TASK-058 に分けた．

t1t4 が最後の 1 か所の修正を始めた（synclocal-implementation-2-5.md）．

5 回目の修正が届いた（synclocal-5.md，snapshot f8391e1e，develop を取り込み済み）．審査席の直しだけでは，共有のフォルダの中の分割の送信が拒否され，再承認の後に分割が空になったので，条件を変えた．事前の承認の範囲を出るため，変えた 2 か所だけを確かめてもらう（synclocal-review-4.md）．

4 回目の審査は小さい要修正 1 件で，審査席の直しとテスト（data/synclocal-review-4/fix.patch）を当てれば承認である（synclocal-review-4.md）．そのまま当てた（snapshot a2b181dd）．全件の試験の後に commit する．

承認され，a4dd9b7b まで push した（fix/sync-local-tree，TASK-045 と 051）．design の VM の初回同期の確認と merge を待つ（orch-to-design-synclocal-6.md）．

develop に merge された（9eeb5434）．design の VM の確認（macOS 27.2.1，2 つのアプリ，ローカルの中継）は 4 項目とも通った．実機 2 台，macOS 26，本番の中継では確かめていない（synclocal-design-4.md）．
<!-- SECTION:NOTES:END -->
