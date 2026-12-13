---
id: TASK-023
title: A〜F の決定と画面をモックの質問一覧に結び付ける
status: Done
assignee: []
created_date: '2026-12-13T21:13:24Z'
updated_date: '2026-12-13T21:27:23Z'
labels:
  - unit:mockquestions
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/screenflow-questions.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/mockquestions-1.md
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/mockquestions-review-1.md
ordinal: 29000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
質問番号や見出しから該当画面へ移れるようにする．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 要求した全項目をオフラインのブラウザで検証し，既存の画面リンクも確認する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
7775c0f8 の拡張を導入し，49件128画面分の移動先を登録．Codex と Claude の両方でスキルを再生成した．

docs/mock-questions 2384654c は拡張6902a08eと一致．6組の再生成，269トークンと規約検査に合格．オフラインで49問の一覧クリック，番号3形式の検索，前後移動で延べ128件，画面名検索と従来のPlayを確認．レビュー承認後に要約表示と用語修正を反映． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
拡張6902a08eの7ファイルと両統合を更新．49問の番号3形式，一覧と128件の移動先，画面名とPlayをオフラインで確認し，6組の再生成と269トークンの検査が通った（eaa62dd8）．
<!-- SECTION:FINAL_SUMMARY:END -->
