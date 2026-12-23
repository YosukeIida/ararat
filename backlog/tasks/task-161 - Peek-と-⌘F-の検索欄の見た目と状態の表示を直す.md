---
id: TASK-161
title: Peek と ⌘F の検索欄の見た目と状態の表示を直す
status: To Do
assignee: []
created_date: '2026-12-23T18:33:06Z'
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
- [ ] #1 Peek: バーが背景の幕と見分けられ，区切り線と影が明暗の両方の外観で見える
- [ ] #2 Peek: アドレスは，アドレス欄と同じ規則のドメインと接続の状態のアイコンで示し，全文を tooltip と VoiceOver で読める
- [ ] #3 Peek: 読み込み中の進捗がバーの下端に出る
- [ ] #4 Peek: Open as Tab が Little Window の Open in と同じ形で ⌘O を示し，Back，Forward，Close にホバーと押下の表示がある
- [ ] #5 Peek: VoiceOver にダイアログの役割と名前が伝わる
- [ ] #6 検索欄: 標準のフォーカス枠を使わず，バーの縁でフォーカスが分かる．影があり，ページの右上から 8 pt 離れ，全部の角が丸い
- [ ] #7 検索欄: 検索のアイコン，右寄せの件数，区切り線，ホバーの表示がある．入力が空の時は前後のボタンが無効になる
- [ ] #8 検索欄: 件数と Not found の変化が VoiceOver に通知される
- [ ] #9 明暗の両方で，文字のコントラスト比が 4.5:1 以上，フォーカスの表示が 3:1 以上である
- [ ] #10 実装の前に，明暗の両方の案の画像を design が確認している．設計書と SQ-9 の文を変えている
<!-- AC:END -->
