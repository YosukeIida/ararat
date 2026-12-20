---
id: TASK-045
title: 2 台目の Mac の初回同期の確認を，オーナーが判断できる内容にする
status: Done
assignee: []
created_date: '2026-12-16T13:46:33Z'
updated_date: '2026-12-17T01:04:27Z'
labels: []
dependencies: []
type: bug
ordinal: 51000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
914b528e からある 2 つの問題で，TASK-044 の VM 検査で見つかった（syncgate-design-2.md）．
(1) 初回同期の確認画面が，オーナーに読めない．タブのない新しい workspace どうしでも「Profile Name f9cf5fba… · directory, This Mac: <null>, Shared: f9cf5fba…」や「Routing Rule ararat-default-google-meet · profile」のような競合が出て，それぞれに 3 つのボタンが付く．2 台目の Mac を加えるオーナーは全員この画面を見る．
(2) 桁数の違うペアリングコードを入力すると，招待が使われてしまう．「Invalid invitation or eight-digit code」と出た後，正しいコードを入れても「Relay returned HTTP 409」で失敗する．
同期を案内する Stable の条件とする．(1) は原因の分析と案を先に作り，design の判断を受けてから実装する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 (1) の原因と案が design に示され，判断を受けてから実装されている
- [ ] #2 オーナーが判断できない競合は，尋ねずに解決される．どう解決したかと，失われる値がないことが示されている
- [ ] #3 残る競合は ID ではなく名前で表示される
- [ ] #4 タブのない新しい workspace どうしでは，競合が 1 件も表示されない
- [x] #5 コードの桁数は中継に接続する前に確かめられ，打ち直した正しいコードで同じ招待を使える
- [ ] #6 残る質問には，どれも解決できる答えがある．答えのないものは，何が問題で何をすればよいかを示し，Enable Sync は押せず，Review Later は使える
- [ ] #7 2 台で値が違う項目は，どのフィールドでも「This Mac」を選んでエラーにならない
- [ ] #8 space を同期から外せる道が画面に残っていないことを，大きすぎる記録のボタンも含めて試験で確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
branch は fix/sync-first-review（4242eeb0 から）．(1) は分析と案まで，(2) は実装まで進める．

design の判断（syncfirst-design-1.md）．プロファイルの対応は最初に名前で尋ね，名前や URL の一致では選ばない．両方とも手付かずの Default だけなら，まとめの画面で確認する．プロファイルを分けたままで，どちらの Mac も Meet の規則を変えていなければ共有側を使う．片方だけが変えた設定は，変えたほうを使ってまとめに書く．Keep Local Only は画面から外す（core は後の task）．審査の前に，design が 4 つの画面の画像を見る．

コードの桁数の修正を commit して push した（審査で approve，syncfirst-review-1.md）．画面の実装を始めた．プロファイルを分けたままのときの Meet の規則と，ページの違うタブの尋ね方は，design に決め直しを頼んだ（orch-to-design-syncfirst-2.md）．

design の 2 回目の判断（syncfirst-design-2.md）．プロファイルを分けたままのときだけ Meet のリンクを開くプロファイルを尋ね，全ての Mac に効くと書く．ページの違うタブは全てまとめて 1 回だけ尋ね，ページ名は選んだ URL に合わせる．オーナーが付けたタブの名前が違うときは別に尋ねる．

画面の実装が届いた（syncfirst-2.md）．develop を取り込み（68d8480b），審査の前に design が画面を見ている．

4 回目の修正が届いた（syncfirst-4.md）．新規どうしは質問 0 で space は 1 つ．条件は「作られた直後と同じ見た目と中身」（syncfirst-design-5.md）．答えた行に Change が付いた．削除済みのプロファイルの件は別の task に分けた．その画面は，最初の 2 文だけを赤にする（syncfirst-design-6.md，未対応）．審査の approve の後，design が VM で新規どうしと，使用中の Mac への参加を確かめる．

3 回目の版の審査は修正が必要だった（syncfirst-review-2.md，must-fix 4 件）．4 回目の差分も続けて審査し，まとめて直す．分割を含むフォルダの件と並び順の件は別の task にした．

Meet の規則がグループで消されていたら，削除を優先し，この Mac からも消えるとまとめに書く．オーナーが変えていなければ尋ねない（syncfirst-design-7.md）．

5 回目の修正が届いた（syncfirst-5.md）．審査の 4 件と細かい点，削除済みのプロファイルの画面の色を直した．4 回目の差分の審査を待って，続けて審査に出す．

4 回目の差分の審査（syncfirst-review-3.md）．must-fix の 1 件は TASK-051 で直す．5 回目の修正（7ea1a74f の snapshot）を審査に出した．私の側の試験は core と FFI 704 件，Swift Testing 1,293 件，XCTest 8 件が成功．

5 回目の版の審査（syncfirst-review-4.md）: 前の 4 件は直った．新しい must-fix が 2 件（合わなくなった保存済みの答えで進めなくなる，多くのエラーに違う文が出る）．6 回目の指示書は syncfirst-implementation-2-8.md で，t1t4 の TASK-053 の分析の後に渡す．

6 回目の修正が届いた（syncfirst-6.md，snapshot 5a524c96）．狭い範囲の審査を待つ（syncfirst-review-5.md）．

6 回目の審査は要修正 1 件（syncfirst-review-5.md）．最初のまとまりを送った後，Keep Both で増えたタブをもう一方の Mac で使うと，初回同期が進まなくなる．直しとテストを足せば，次の審査なしで承認になる．指示は syncfirst-implementation-2-9.md で，TASK-051 の後に渡す．

7 回目の修正が届いた（syncfirst-7.md，snapshot 2048ae2a）．審査席の直しの範囲を超える変更が 1 か所（アーカイブの状態が違うときの扱い）あるので，TASK-051 の確認と合わせて審査席が見る（synclocal-review-2.md）．両方の Mac が初回の公開中に編集する試験では，2,400 件のうち 13 件で編集を送れなかった．修正前からあり，TASK-041 と合わせて確かめる．

審査で承認された（synclocal-review-2.md）．push 済み（fix/sync-first-review の 6fd5f684）．TASK-051 と同じ release に入れる．design が VM で確かめてから merge する．

承認され，a4dd9b7b まで push した（fix/sync-local-tree，TASK-045 と 051）．design の VM の初回同期の確認と merge を待つ（orch-to-design-synclocal-6.md）．

design が手元で merge し，試験と VM の確認を始めた．

develop に merge された（9eeb5434）．design の VM の確認（macOS 27.2.1，2 つのアプリ，ローカルの中継）は 4 項目とも通った．実機 2 台，macOS 26，本番の中継では確かめていない（synclocal-design-4.md）．
<!-- SECTION:NOTES:END -->
