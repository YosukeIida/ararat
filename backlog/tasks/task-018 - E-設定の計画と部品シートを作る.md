---
id: TASK-018
title: E 設定の計画と部品シートを作る
status: Done
assignee: []
created_date: '2026-12-13T18:40:42Z'
updated_date: '2026-12-13T20:35:06Z'
labels:
  - unit:stage2e
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2e-1.md
ordinal: 24000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 設定の部品と状態を比較する画面が無い．
なぜ: ほかの画面と同じ操作や寸法を使っているか判断できない．
終わり: 日英の計画と図，部品シートとインスペクタをそろえ，共通のトークンを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の遷移を維持し，共通の描画処理を使い，全モックの値の一致を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
docs/settings-stage2 で日英の計画と部品を作成中．

日英の計画と部品の動作，値の共通化を照合中．

日英の計画と部品の動作，値の共通化を照合中．

docs/settings-stage2 b813d2a8 を push．再レビュー承認．D の Settings と Ready だけ変更，E と About の行も共通．通常の題は SwiftUI の .title.bold() で実測22 pt，About は26 pt．235トークン合格．D と E を送り直してください． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
236画面，2690遷移，21シート．D と設定の窓を共通化し，235トークンを照合（62876003）．
<!-- SECTION:FINAL_SUMMARY:END -->
