---
id: TASK-019
title: F 外観と取り込みの計画と部品シートを作る
status: Done
assignee: []
created_date: '2026-12-13T18:40:42Z'
updated_date: '2026-12-13T21:11:48Z'
labels:
  - unit:stage2f
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2f-1.md
ordinal: 25000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 外観と取り込みの部品と状態を比較する画面が無い．
なぜ: ほかの画面と同じ操作や寸法を使っているか判断できない．
終わり: 日英の計画と図，部品シートとインスペクタをそろえ，共通のトークンを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の遷移を維持し，共通の描画処理を使い，全モックの値の一致を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
docs/look-import-onboarding-stage2 で日英の計画と部品を作成中．

日英の計画と部品の動作，値の共通化を照合中．

日英の計画と部品の動作，値の共通化を照合中．

docs/look-import-onboarding-stage2 1368a2f2 に 10e931d0 を取り込み，日英の仕様と照合表に9zzzfを反映．review-2 承認，6組の再生成一致，269トークンと規約検査合格．9zzzg は別記します． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
F の584画面，1128遷移，10シートと日英の資料を統合．再生成一致，269トークンと規約検査合格（98000248）．
<!-- SECTION:FINAL_SUMMARY:END -->
