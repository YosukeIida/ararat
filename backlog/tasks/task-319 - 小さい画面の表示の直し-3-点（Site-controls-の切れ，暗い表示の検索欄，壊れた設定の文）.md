---
id: TASK-319
title: 小さい画面の表示の直し 3 点（Site controls の切れ，暗い表示の検索欄，壊れた設定の文）
status: In Progress
assignee: []
created_date: '2026-12-29T00:07:08Z'
updated_date: '2026-12-29T06:33:08Z'
labels: []
dependencies: []
priority: low
ordinal: 325000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の VM の確認（data/protected-vm/shots/）で見つかった．前からある．(1) Site controls の「Automatic picture-in-picture」が「Automatic pi…」と切れて，何の許可か分からない．(2) 暗い表示で，設定の検索欄の「Search」がほとんど見えない．(3) 設定ファイルが壊れた時の dialog に「Chromium」と出る（Ararat の名前にする）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 3 点を直し，明るい表示と暗い表示の写しで確かめる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（small-screens，medium）に出した．0.0.18 の Preview には入れない

2026-12-29: 直しが届いた（e89ebcc14）．差分は確認済み．試験の期待 2 か所を親が直し，Swift の全件を流し直し中．画面とエンジンの文字列の確認は 0.0.19 の束で

2026-12-29: 0.0.19 の束の Swift 全件 1,699 件合格．残り: 画面の写し
<!-- SECTION:NOTES:END -->
