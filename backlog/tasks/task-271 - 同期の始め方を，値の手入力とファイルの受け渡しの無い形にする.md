---
id: TASK-271
title: 同期の始め方を，値の手入力とファイルの受け渡しの無い形にする
status: Blocked
assignee: []
created_date: '2026-12-27T05:07:06Z'
updated_date: '2026-12-28T10:57:50Z'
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
- [x] #1 1 台目: 3 つの値が最初から入り，画面の 1 行のコマンドをコピーして実行し，Paste を押すとグループができる
- [x] #2 2 台目: 1 台目のリンクと 8 桁のコードだけで参加できる．3 つの値を入れない
- [x] #3 別の中継を使う人は，今までどおり値を変えられる
- [x] #4 24 語のフレーズを控える画面が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 実装とレビューが済み，止める指摘 3 件（違うサーバーに気付けない，新しい世代に参加できない，作り直すと行き止まり）を直した．実際の画面で Copy，承認，Paste を通す確認は，owner の最初の設定が初めてになる．最終候補（pstack/easy-sync-review/work）に入っている．Swift 1,629 件合格．中継の全件と VM の確認中で，合格したら 0.0.11-preview.7 と 0.0.11 に入る

2026-12-27: develop に統合した．中継の試験で 1 台目から 2 台目まで通る．実際の画面で Copy，承認，Paste を通すのは owner の最初の設定が初めてになるので，それが済むまで閉じない

2026-12-28: 作業は済んでいる（条件 4 件とも合格）．owner が自分の Mac で最初の設定を終えるのを待っている
<!-- SECTION:NOTES:END -->
