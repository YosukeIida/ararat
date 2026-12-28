---
id: TASK-315
title: 変換を始める前の上下キーで，コマンドバーの検索候補を選べるようにする
status: Review
assignee: []
created_date: '2026-12-28T19:38:38Z'
updated_date: '2026-12-28T22:14:52Z'
labels:
  - command-bar
dependencies: []
references:
  - macos/Sources/AraratUI/CommandTextField.swift
  - macos/Tests/AraratUITests/CommandFieldInputTests.swift
  - macos/Tests/AraratUITests/CommandBarTests.swift
  - macos/Sources/Ararat/CommandBarCheck.swift
priority: medium
type: enhancement
ordinal: 321000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の依頼と承認（2026-12-29）: コマンドバーで，日本語の変換を始める前に上下キーを押すと，検索候補ではなく入力位置が動く．検索候補を動かしたい．

変換前の「ものりしっく」でも検索候補は出ていて，下に「↑↓ Select」と表示されるので，表示と動作が合わない．今は意図した作りで，変換中の文字がある間の Return，上下，Esc を全部入力メソッドに任せている．

決めた動き:

| 状態 | 上下キー |
| --- | --- |
| 変換前（下線つきの，変換していない文字） | 検索候補を選ぶ．入力中の文字はそのまま確定する |
| 変換中（変換候補を選んでいる） | 変換候補を選ぶ（今のまま） |
| 確定後 | 検索候補を選ぶ（今のまま） |

Return，Esc，左右キー，修飾キーつきの上下キーは変えない．

今の実装: `CommandTextField.swift` の `isCompositionCommand` が，変換中の上下を捨てる．入力メソッドが上下キーを先に処理すると見えるので，`doCommand` だけでなく `CommandFieldEditor.keyDown` で先に受ける必要がある見込み（未確認）．

未確認: 変換前と変換中を確実に見分ける方法．候補は，marked text の選択範囲と文節の下線，変換キーを押したかの記録．owner の環境は macOS の日本語入力（ローマ字）で，ライブ変換と予測候補は切ってある．見分けられない状態では，入力メソッドに任せる（今の動き）．どの入力メソッドでも見分けられないと分かったら，実装を広げずに owner に戻す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 変換前の文字がある時に上下キーを押すと，その文字が確定し，検索候補の選択が1つ動く
- [x] #2 変換候補を選んでいる間の上下キーは，変換候補だけを動かし，検索候補の選択を変えない
- [x] #3 変換を確定するReturnで検索候補が開かず，変換中のEscでコマンドバーが閉じない
- [x] #4 macOSの日本語入力で，ライブ変換と予測候補のそれぞれの入と切について，実際のキー入力で動きを確認し，結果を記録する
- [x] #5 見分けられない状態では，入力メソッドに上下キーを渡す
- [x] #6 markedReturnAndArrowsStayWithTheInputMethodとreturnAndArrowsGoToTheInputMethodWhileTextIsMarkedとCommandBarCheckのmarked_commandsを，新しい動きに合わせて直す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 着手（ime-arrows，Codex medium）．先に，実際の日本語入力が渡す値を記録する小さい道具を作り，VM で確かめてから見分け方を決める．0.0.17 向け

2026-12-29: 実装の案が届いた（ime-arrows，321fa6f8c）．「末尾に入力位置があり，全体が同じ細い下線で，文節の分割が無い」時だけを変換前とする仮説で，まだ測っていない．ime-probe（Claude medium）が，公開前の検査の後に VM の実際の日本語入力で測る

2026-12-29: 実際の日本語入力（41 の手順 × ライブ変換と予測候補の 4 通り）で測り，見分け方を直した（4baa8e239）．最初の案は，ライブ変換が切の時（owner の設定）に効かなかった．変換中を変換前と誤る操作は 0 件．確定の時に Web の検索候補が消える不具合も直した．記録: data/ime-315/results/，reports/ime-probe-final.txt．0.0.17 の束に入れた．**予測候補の一覧が出ていて，まだ選んでいない時は，変換前と区別できず，上下は検索候補を動かす**（予測候補には Tab で入る）．owner は予測候補を切っているので影響しない
<!-- SECTION:NOTES:END -->
