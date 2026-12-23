---
id: TASK-142
title: Space を消した Mac と，その Space のタブを Archive へ移した Mac の間で，編集が保留のまま残らないようにする
status: To Do
assignee: []
created_date: '2026-12-23T04:10:12Z'
updated_date: '2026-12-23T13:11:55Z'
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

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23（審査 62 と決定 308）: 差し戻し 2 点．(1) Archive から戻す編集と Space の削除の競合で，後から参加した Mac だけ Today になる → 送る側で Archive のまま送る．削除を知った後に戻す操作は効くこと．(2) 受信していないタブが 450 件以上の Space の削除が上限超過 → 削除より前の編集として分けて送る．削除と同時に別の Space へ移したタブが Archive に入ることは受け入れる（Preview の既知の問題に載せる）．前の版のグループの移行は作らない．Preview の公開の後に共有の記録の形を変える時は，移行が要る．

2026-12-23（決定 310）: Archive から戻して残る Space へ移したタブが，消した側が先に同期した時だけ Archive に入ることは受け入れる．「どの順でも同じ結果」は「どの順でも全部の Mac が同じ内容になる」の意味とする（移していないタブは，どの順でも Archive）．戻す編集を Archive のままにする時は，前の保存期限を引き継がず，期限を持たせない（引き継ぐと，利用者が残そうとしたタブが完全に消え得る）．フレーズでの復旧の後の確認も統合の条件．

2026-12-23（決定 317）: 統合は TASK-150 の直しを待ち，同じ branch で一緒に入れる．新しい 500 個の乱数は，直しを入れた版で流し直す．

2026-12-23（再審査 2-64）: 差し戻し 2 点．(1) 待っている削除が，ほかの Mac が先に同期した移動と保存期限を古い内容で上書きする → 送る直前に見直す．(2) Space を続けて消すと送信が 10〜20 回になる → 1 回に入る時は一緒に送る．
<!-- SECTION:NOTES:END -->
