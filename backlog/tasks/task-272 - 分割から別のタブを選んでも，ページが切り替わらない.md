---
id: TASK-272
title: 分割から別のタブを選んでも，ページが切り替わらない
status: Done
assignee: []
created_date: '2026-12-27T05:41:22Z'
updated_date: '2026-12-27T07:56:41Z'
labels: []
dependencies: []
priority: high
ordinal: 278000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
VM（data/gate035-hand/result.md の「preview.6 からある不具合」）で，preview.6 と次の候補の両方で 3 回中 3 回起きた．サイドバーとアドレスだけ変わり，ページは分割のまま．0.0.11 に入れる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 分割を表示した後に別のタブを 1 回押すと，そのページが出る
- [x] #2 分割を作った直後，片側で移動した後，片側にフォーカスがある時，窓が 2 つある時も同じ
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 原因は，押している間に選択が終わると，離した時に表示の保留の解除が漏れること．SidebarView の 1 行で直した．0.0.10 にも同じ漏れがある．最終候補（pstack/easy-sync-review/work）に入っている．Swift 1,629 件合格．中継の全件と VM の確認中で，合格したら 0.0.11-preview.7 と 0.0.11 に入る

2026-12-27: 全 VM に合格し，develop に統合した
<!-- SECTION:NOTES:END -->
