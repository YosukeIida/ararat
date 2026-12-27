---
id: TASK-266
title: ⇧⌘W（Close Window）が窓を閉じず，開いているタブを Archive に移す
status: Done
assignee: []
created_date: '2026-12-26T22:42:08Z'
updated_date: '2026-12-27T02:26:48Z'
labels: []
dependencies: []
priority: high
ordinal: 272000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
VM（data/gate033-hand）で見つかった．preview.5 でも同じ．赤いボタンでは起きない．IDC_CLOSE_WINDOW が表示中のプロファイルの Browser だけを閉じる道に入る．Codex（close-window）が直している
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ⇧⌘W とメニューの Close Window が，赤いボタンと同じ結果になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: VM（data/gate034-hand/result.md）で，窓が閉じ，タブが Archive に移らず，開き直すと戻る事を見た．develop に統合した．気付き: ページを表示していない窓，Little Window，ポップアップ，DevTools の窓では ⇧⌘W は割り当てが無く，⌘W で閉じる
<!-- SECTION:NOTES:END -->
