---
id: TASK-022
title: screen-flow に質問一覧と検索，直リンクを加える
status: Done
assignee: []
created_date: '2026-12-13T21:13:24Z'
updated_date: '2026-12-13T21:26:54Z'
labels:
  - unit:questions
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/screenflow-questions.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/questions-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/questions-review-1.md
ordinal: 28000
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
Chatの例とHTMLの自動検査が通り，拡張の差分をレビュー中．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
拡張の feat/question-navigation は 7775c0f8 と 6902a08e でローカルコミットした．5テスト合格．Chat 例は一覧，直リンク，質問・決定の1行表示，検索を確認．320〜1920 pxの77通りで検索欄と前後ボタンを検査．push，merge，tag，releaseなし．
<!-- SECTION:FINAL_SUMMARY:END -->
