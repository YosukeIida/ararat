---
id: TASK-271
title: 同期の始め方を，値の手入力とファイルの受け渡しの無い形にする
status: To Do
assignee: []
created_date: '2026-12-27T05:07:06Z'
labels: []
dependencies: []
priority: high
ordinal: 277000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
今は，1 台目で origin，世代，公開鍵の 3 つを入れ，申請のファイルを書き出し，ターミナルで署名し，証明のファイルを読み込む．2 台目でも 3 つを入れる．owner が「面倒」と言い，Brave の sync chain に近い形を承認した（2026-12-27）．署名，暗号化，中継の規約は変えない．0.0.11 に入れる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 1 台目: 3 つの値が最初から入り，画面の 1 行のコマンドをコピーして実行し，Paste を押すとグループができる
- [ ] #2 2 台目: 1 台目のリンクと 8 桁のコードだけで参加できる．3 つの値を入れない
- [ ] #3 別の中継を使う人は，今までどおり値を変えられる
- [ ] #4 24 語のフレーズを控える画面が残る
<!-- AC:END -->
