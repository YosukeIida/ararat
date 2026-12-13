---
id: TASK-015
title: B サイドバーの状態と窓の計画と部品シートを作る
status: Done
assignee: []
created_date: '2026-12-13T18:40:40Z'
updated_date: '2026-12-13T19:08:17Z'
labels:
  - unit:stage2b
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2b-2.md
ordinal: 21000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: サイドバーの状態と窓の部品と状態を比較する画面が無い．
なぜ: ほかの画面と同じ操作や寸法を使っているか判断できない．
終わり: 日英の計画と図，部品シートとインスペクタをそろえ，共通のトークンを検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の遷移を維持し，共通の描画処理を使い，全モックの値の一致を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
docs/sidebar-state-stage2 で日英の計画と部品を作成中．

日英の計画と部品の動作，値の共通化を照合中．

日英の計画と部品の動作，値の共通化を照合中．

B docs/sidebar-state-stage2 45f4b15a．175画面249遷移，15シート．FR-008 の4条件を日英に反映し共通描画に移行．A は HTML 一致，84トークンとレビュー合格． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
日英の設計とFR-008を反映し，175画面249遷移と84トークンを検査（2a3dc69b）．
<!-- SECTION:FINAL_SUMMARY:END -->
