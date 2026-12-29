---
id: TASK-322
title: 起動の時だけ履歴を読めなかったタブが，後から開いた時に sessionStorage を失う
status: To Do
assignee: []
created_date: '2026-12-29T07:22:35Z'
labels: []
dependencies: []
priority: low
ordinal: 328000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-314 の直しのレビュー（reports/history-cleanup-4-review-final.txt）から．0.0.17 でも同じ．起動の後に読めるようになってから開くと，戻る・進むは戻るが，sessionStorage は空で，新しい ID が前の ID を上書きする．直すなら，掃除を止めた起動の時だけ，保存済みの ID から領域を作り直す．あわせて，HistoryWatcher の起動の処理から復元までを通す自動の試験を足す（今の browser test は SessionIds と Restore を直接呼ぶので，0.0.19 の後退を見つけられなかった）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 起動の時だけ読めなかったタブを後から開いても，前の sessionStorage が戻る
- [ ] #2 起動の処理を通す試験が，1 つ読めない時にほかのタブが戻らない誤りを見つける
<!-- AC:END -->
