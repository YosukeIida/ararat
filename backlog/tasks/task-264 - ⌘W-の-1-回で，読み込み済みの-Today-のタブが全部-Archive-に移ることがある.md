---
id: TASK-264
title: ⌘W の 1 回で，読み込み済みの Today のタブが全部 Archive に移ることがある
status: Done
assignee: []
created_date: '2026-12-26T21:07:31Z'
updated_date: '2026-12-26T22:49:26Z'
labels: []
dependencies: []
priority: high
ordinal: 270000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
161ffc86 の VM（data/gate032-hand/result.md の 2）で，アプリが固まって強制終了した後の 1 回の起動の間に，5 回中 5 回起きた．12 枚が約 10 ミリ秒で移った．読み込んでいないタブは残る．タブは Archive に残る．開き直すと起きず，その後の 14 回，新しい VM の 2 回，preview.5 では起きていない．当時の DB とログは残っていない．Codex（close-all-tabs，astra max）が原因を調べている
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 原因が分かり，⌘W で閉じるのが選択中の 1 つだけになる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 原因（Codex，docs/reviews/2026-12-27-close-tab.ja.md）: ⌘W のメニューの判定が，同じ窓で最初に作られた Browser（プロファイル）のタブ数を見ていた．先に開いたプロファイルの Space が空で，後のプロファイルにタブがあると，⌘W が Close Window になり，表示中のプロファイルの読み込み済みのタブが全部閉じる．preview.5 でも同じ条件で起き得る．エンジンの patch（app-controller-hooks）で表示中の Browser を見るように直した．エンジンを作り直し，VM で preview.5 での再現と直った事を見る

2026-12-27: VM（data/gate033-hand/result.md）で，preview.5 では 4 枚とも Archive に移る事を再現し，直した版では 1 枚ずつ閉じた．develop に統合した
<!-- SECTION:NOTES:END -->
