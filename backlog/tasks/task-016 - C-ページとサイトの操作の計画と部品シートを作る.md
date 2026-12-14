---
id: TASK-016
title: C ページとサイトの操作の計画と部品シートを作る
status: Done
assignee: []
created_date: '2026-12-13T18:40:41Z'
updated_date: '2026-12-13T19:44:24Z'
labels:
  - unit:stage2c
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2c-2.md
ordinal: 22000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: ページとサイトの操作の部品と状態を比較する画面が無い．
なぜ: ほかの画面と同じ操作や寸法を使っているか判断できない．
終わり: 日英の計画と図，部品シートとインスペクタをそろえ，共通のトークンを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の遷移を維持し，共通の描画処理を使い，全モックの値の一致を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
docs/page-site-stage2 で日英の計画と部品を作成中．

日英の計画と部品の動作，値の共通化を照合中．

行の閉じるボタンの寸法と描画の共通化を修正予定．

日英の計画と部品の動作，値の共通化を照合中．

C docs/page-site-stage2 0b1b5260 は b545ea99 を取り込み SQ6・7実装済みに更新．グリッド40 ptと欄外32 ptをSwiftから取得．297画面，490遷移，16シート，124トークン．A〜E再生成一致，検査合格． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
297画面，490遷移，16部品シートと日英の設計資料を統合．共通124トークンとA〜Eの再生成を検証（c3b9a7e5）．
<!-- SECTION:FINAL_SUMMARY:END -->
