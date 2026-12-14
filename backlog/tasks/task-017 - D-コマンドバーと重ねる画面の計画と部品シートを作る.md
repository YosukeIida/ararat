---
id: TASK-017
title: D コマンドバーと重ねる画面の計画と部品シートを作る
status: Done
assignee: []
created_date: '2026-12-13T18:40:41Z'
updated_date: '2026-12-13T20:11:37Z'
labels:
  - unit:stage2d
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2d-2.md
ordinal: 23000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: コマンドバーと重ねる画面の部品と状態を比較する画面が無い．
なぜ: ほかの画面と同じ操作や寸法を使っているか判断できない．
終わり: 日英の計画と図，部品シートとインスペクタをそろえ，共通のトークンを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の遷移を維持し，共通の描画処理を使い，全モックの値の一致を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
docs/command-overlay-stage2 で日英の計画と部品を作成中．

日英の計画と部品の動作，値の共通化を照合中．

日英の計画と部品の動作，値の共通化を照合中．

docs/command-overlay-stage2 582b7d85 を push 済み．165画面327遷移13シート．通知は共通化し，A の1画面と C の8画面だけ変更．182トークンと再生成一致，review-2 承認済み．A，C，D を送り直してください． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
165画面と327遷移，13シートを照合．A と C の通知を共通化し，182トークンを確認（68143692）．
<!-- SECTION:FINAL_SUMMARY:END -->
