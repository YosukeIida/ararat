---
id: TASK-142
title: Space を消した Mac と，その Space のタブを Archive へ移した Mac の間で，編集が保留のまま残らないようにする
status: To Do
assignee: []
created_date: '2026-12-23T04:10:12Z'
labels: []
dependencies:
  - TASK-118
priority: high
ordinal: 148000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 276）．前からある不具合．

1. A と B に同じ Space がある．
2. B がオフラインの間に，その Space でタブを開いて Archive へ移す．または，既にあるタブを固定へ移す．
3. A がその Space を消し，B が受け取る．
4. B の操作が検証の保留のまま残り，ほかの Mac に届かない．設定に「Ararat couldn’t validate an edit.」が出続け，画面から抜けられない．タブは B に残る．

原因: Archive 済みのタブの操作が，消えた Space を親に指したまま送信へ回る．tree.rs の detached_archive は Archive 済みのタブを修復の対象から外す．乱数の試験は，この順の操作を作らない．

根拠: reports/syncrecover-review-51.md，直しの案は同ディレクトリの send-archived.patch．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 消えた Space のタブは，どの Mac でも Archive に残り，URL，題名，Archive に入れた時刻を保つ．固定へ移したタブも同じ
- [ ] #2 届く順序を入れ替えても，全部の Mac の内容が一致する
- [ ] #3 既に保留で残っている編集も，更新の後に操作なしで解ける
- [ ] #4 フォルダの中のタブ，フォルダごとの移動，複数のタブの一括の Archive でも成り立つ
- [ ] #5 本当に検証に通らない編集は，これまでどおり保留になる
- [ ] #6 乱数の試験が，受信の前の Archive への移動，固定への移動，Space の間の移動を含み，直す前の版で失敗する
<!-- AC:END -->
