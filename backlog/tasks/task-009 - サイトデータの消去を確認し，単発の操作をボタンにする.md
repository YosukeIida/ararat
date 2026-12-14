---
id: TASK-009
title: サイトデータの消去を確認し，単発の操作をボタンにする
status: Done
assignee: []
created_date: '2026-12-13T18:05:07Z'
updated_date: '2026-12-13T19:55:04Z'
labels:
  - unit:settingscontrols
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/settingscontrols-1.md
ordinal: 15000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 消去が即時で単発操作がスイッチに見える．
なぜ: 意図しないサインアウトや誤操作が起こる．
終わり: 消去は確認後のみ実行し，単発の操作にはボタンを使う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 E-SQ-3/7 消去は確認後のみ実行し，単発の操作にはボタンを使う．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
fix/settings-controls で実装中．

実装とテスト，日英の記述をレビュー中．

fix/settings-controls d3d155d7（基点4e83fa3e）レビュー承認済み．screen-settings-websites+png screen-settings-extensions+png webstore-fixture．extgrid 統合後に develop を取り込むので，bundle はその SHA をお待ちください． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
消去の確認とInstallボタンを追加．9zzvは両OS各25件合格，Cancelで保持，Clearで対象だけ消去（a518995e）．
<!-- SECTION:FINAL_SUMMARY:END -->
