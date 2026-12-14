---
id: TASK-036
title: 画面撮影の失敗の理由を検査の記録に残す
status: Done
assignee: []
created_date: '2026-12-14T12:06:21Z'
updated_date: '2026-12-14T12:16:58Z'
labels:
  - unit:capturereason
dependencies: []
ordinal: 42000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
9zzzzg の 27 で screen-settings-appearance の capture が nil を返した．promptScreenScreenshot（main.swift:8300–8303）は promptScreenScreenshotResult の ScreenCaptureFailure を try? で捨てるため，理由が .err に残らない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 撮影の失敗のたびに，名前と ScreenCaptureFailure の値が検査の .err に trace として残る
- [x] #2 既存の呼び出し元の戻り値と判定は変えない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2890e5ef（fix/capture-failure-reason）．review-1 で承認．design の merge と，両 OS の all のやり直しを待つ．

d649043e で develop に統合した．VM で失敗の行を確かめるのは 9zzzzi 以降（撮影が失敗したとき）．
<!-- SECTION:NOTES:END -->
