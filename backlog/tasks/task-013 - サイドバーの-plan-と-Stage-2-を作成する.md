---
id: TASK-013
title: サイドバーの plan と Stage 2 を作成する
status: Done
assignee: []
created_date: '2026-12-13T18:05:08Z'
updated_date: '2026-12-13T18:49:09Z'
labels:
  - unit:stage2a
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2a-2.md
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/stage2-format.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/stage2a-3.md
ordinal: 19000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: Stage 1 では部品と寸法を比較できない．
なぜ: 他の画面で同じ部品を別に描くと色と寸法がずれる．
終わり: A に部品と寸法を表示し，B〜F と描画を共有して差を CI で検出する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A の部品・寸法を検証し，共通の生成処理への移行前後で表示を保つ．
- [x] #2 CI で生成物のトークンの不一致を検出する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
A の統合後，design の承認で docs/sidebar-stage2 に着手．

日英の計画とモックの部品，寸法をレビュー中．

A docs/sidebar-stage2 9b4152b8．日英の計画，127画面150遷移，部品11シート134例，49トークン，図5点と負例を確認．必須指摘なし．specs/001-sidebar/mock/index.html の #sf-components と #sf-tokens で確認できます．B以降の形式の判断をお願いします． design の確認と統合待ち．

A の形式は承認済み．CI と B〜F で共有する描画処理を追加する．

CI 追加と共通部品への移行後も HTML のバイト一致を確認．

A docs/sidebar-stage2 91faf0f5．CI の規約検査に追加し，共通の mock_tokens.py と mock_components.py を使用．生成した HTML は 9b4152b8 と完全一致．検査とレビュー合格です． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
日英の計画，共通の描画関数とCIを統合．127画面，150遷移，49トークンを検証（91faf0f5）．
<!-- SECTION:FINAL_SUMMARY:END -->
