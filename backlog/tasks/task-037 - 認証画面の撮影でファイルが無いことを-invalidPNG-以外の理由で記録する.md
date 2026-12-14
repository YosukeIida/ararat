---
id: TASK-037
title: 認証画面の撮影でファイルが無いことを invalidPNG 以外の理由で記録する
status: Done
assignee: []
created_date: '2026-12-14T12:16:58Z'
updated_date: '2026-12-14T16:12:36Z'
labels:
  - unit:capturemissing
dependencies: []
ordinal: 43000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-036 の review の nit 2．SettingsPasswordsRealAuthCheck.swift:324 は screencapture の終了後にファイルが無いことを invalidPNG と記録する．これは PNG が不正という意味なので，読む人に理由を誤らせる．ゲートは止めない小さな単位の候補．reports/capturereason-review-1.md
<!-- SECTION:DESCRIPTION:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
7073876b（fix/capture-missing-file-reason）．review-1 で承認．Preview の公開の後に design が merge する．

07654918 で develop に merge された（Preview v0.0.2-preview.20 の公開の後）．
<!-- SECTION:NOTES:END -->
