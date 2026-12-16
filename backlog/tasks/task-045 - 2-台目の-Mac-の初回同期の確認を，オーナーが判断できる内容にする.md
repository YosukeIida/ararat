---
id: TASK-045
title: 2 台目の Mac の初回同期の確認を，オーナーが判断できる内容にする
status: In Progress
assignee: []
created_date: '2026-12-16T13:46:33Z'
updated_date: '2026-12-16T16:28:29Z'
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
<!-- SECTION:NOTES:END -->
