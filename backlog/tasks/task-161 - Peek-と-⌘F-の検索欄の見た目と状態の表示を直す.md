---
id: TASK-161
title: Peek と ⌘F の検索欄の見た目と状態の表示を直す
status: Done
assignee: []
created_date: '2026-12-23T18:33:06Z'
updated_date: '2026-12-25T10:20:25Z'
labels: []
dependencies: []
priority: medium
ordinal: 167000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の決定（2026-12-24）．いまの画面: ~/.config/herdr-agent-team/ararat/reports/vm9/peek-light.png，find-bar-light.png．対象: macos/Sources/Ararat/PeekCard.swift，macos/Sources/AraratUI/FindBarView.swift．Peek のカードの大きさ，開閉の動き，Reduce Motion，検索の Enter と ⇧Enter は変えない．検索欄は specs/004-command-overlay の SQ-9（角から離さない）を変更する．次の Preview には入れない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Peek: バーが背景の幕と見分けられ，区切り線と影が明暗の両方の外観で見える
- [x] #2 Peek: アドレスは，アドレス欄と同じ規則のドメインと接続の状態のアイコンで示し，全文を tooltip と VoiceOver で読める
- [x] #3 Peek: 読み込み中の進捗がバーの下端に出る
- [x] #4 Peek: Open as Tab が Little Window の Open in と同じ形で ⌘O を示し，Back，Forward，Close にホバーと押下の表示がある
- [x] #5 Peek: VoiceOver にダイアログの役割と名前が伝わる
- [x] #6 検索欄: 標準のフォーカス枠を使わず，バーの縁でフォーカスが分かる．影があり，ページの右上から 8 pt 離れ，全部の角が丸い
- [x] #7 検索欄: 検索のアイコン，右寄せの件数，区切り線，ホバーの表示がある．入力が空の時は前後のボタンが無効になる
- [x] #8 検索欄: 件数と Not found の変化が VoiceOver に通知される
- [x] #9 明暗の両方で，文字のコントラスト比が 4.5:1 以上，フォーカスの表示が 3:1 以上である
- [x] #10 実装の前に，明暗の両方の案の画像を design が確認している．設計書と SQ-9 の文を変えている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop 982bf646 に統合した．実画面は macOS 27 の明るい外観と，プライベートの窓（暗い外観）で確認した（#1，#3，#5，#6，#7）．#5 は AX の名前での確認で，VoiceOver の音声は聞いていない．#9 は色の計算での確認（reports/peekfind-1.md）で，コントラストを上げる設定は見ていない．残り: #2 の tooltip と VoiceOver，#4 の実画面，#8 の VoiceOver の通知．

残りは画面の確認だけ．画面の確認をまとめる task で見る

実装済み．レビューの子は動いていない．残りは VM での画面の確認で，TASK-195 でまとめて行う（未着手）

2026-12-25: 統合は済み．画面の確認だけが残り，誰も担当していなかった．097・173・197 の VM の確認で一緒に見る

2026-12-25: VM（macOS 27）で #2 と #4 を確認した．#8 は，通知を受け取る方法が VM に無く確認できていない．コードと試験で通知が出ることを確かめる形に替える

2026-12-25: #8 の件数と Not found の通知は，対象，名前，内容，優先度，重複しないことを確かめる試験が TASK-210 の版（38499e46）に入り，合格した．その統合の後に #8 に印を付ける．実際の読み上げは聞いていない

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
