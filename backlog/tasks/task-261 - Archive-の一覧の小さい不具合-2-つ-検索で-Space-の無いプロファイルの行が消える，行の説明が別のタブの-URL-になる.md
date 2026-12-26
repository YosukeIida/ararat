---
id: TASK-261
title: 'Archive の一覧の小さい不具合 2 つ: 検索で Space の無いプロファイルの行が消える，行の説明が別のタブの URL になる'
status: Done
assignee: []
created_date: '2026-12-26T11:30:15Z'
updated_date: '2026-12-26T22:49:26Z'
labels: []
dependencies: []
priority: low
ordinal: 267000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補の VM（data/gate031-hand/result.md の不具合 2 と 3，画像 5-07，5-08）で見つかった．「Fay / 2 archived tabs / New Space…」の行は，検索欄に Fay と入れると消える．Page Fay1 の行の help が Fold2 の URL だった（アクセシビリティの値で見ただけ．行の使い回しで古い値が残る疑い）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 プロファイルの名前で検索すると，その行が残る
- [x] #2 行の説明が，その行のタブの URL になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．検索でプロファイル名とタブの題名，URL に一致する行を残し，行の説明を表示中のタブに合わせた．合わせた形でコア 1,282，ffi 204，中継 1,097，Swift 1,613 件が合格．次の候補の VM で見てから Done にする

2026-12-27: VM で，幅 520 でも重ならない事を見た．develop に統合した
<!-- SECTION:NOTES:END -->
