---
id: TASK-032
title: 拡張ポップアップの保存前に通常タブと保存内容の一致を待つ
status: Done
assignee: []
created_date: '2026-12-14T09:10:56Z'
updated_date: '2026-12-14T10:05:15Z'
labels:
  - unit:popupbaseline
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/popupbaseline-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/popupbaseline-2.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/popupbaseline-3.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/gate007-1.md
ordinal: 38000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 phase 61 で setPageOnlyBaseline を通してから行を比較する
- [x] #2 比較前後の差分，取得不能と前面を区別し，VM で確認する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-032 test/popup-menu-baseline 8bed9f0f は承認済み，直列とビルド合格．page-only-extension-popup の .err の diff と tab_fields を照合します．031 と033 がそろったら3件合わせた VM 用 SHA も作れます． design の確認と統合待ち．

8bed9f0f に加え，probe.js の #popup の処理末尾の report を待ってから保存内容を比較する．題名を除外しない．

TASK-032 の後続 3f004fe0 を push．作成報告と保存一致を待ち，全文比較を維持．レビュー承認，直列とビルド合格．両 OS の page-only-extension-popup をお願いします． design の確認と統合待ち．

9zzzx 26.4 合格．27 では通常タブの saved_title が ⌘S 前に既に変化．実タブと保存は一致．phase 61 から送信直前までだけ probe の題の変化を許し，送信直前に保存一致を確認して以後は全文比較する．

TASK-032 5008a669 を push．61→62 は probe の saved_title だけを許し，⌘S 直前に保存一致を確認して以後は全文比較．レビュー承認，直列とビルド合格．両 OS の page-only-extension-popup の再実行をお願いします． design の確認と統合待ち．

9zzzzb 両 OS phase 64 合格．通常タブ保存一致，送信前・送信後・取消後の差は空．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
通常タブの作成報告と保存一致を待ち，⌘S の直前から取消後まで題名も比較．9zzzzb は両 OS とも合格（3a16ac66）．
<!-- SECTION:FINAL_SUMMARY:END -->
