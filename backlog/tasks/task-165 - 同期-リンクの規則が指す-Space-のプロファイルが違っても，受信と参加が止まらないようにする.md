---
id: TASK-165
title: '同期: リンクの規則が指す Space のプロファイルが違っても，受信と参加が止まらないようにする'
status: To Do
assignee: []
created_date: '2026-12-23T21:18:16Z'
updated_date: '2026-12-23T22:29:05Z'
labels: []
dependencies: []
priority: high
ordinal: 171000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 423）．A が Arc を取り込み，その Space を行き先にする規則を作り，同じ頃に B が同じ Space を別のプロファイルで取り込むと，3 台目の受信と新しい Mac の参加が Unverified item reference で止まる．前からある．受け取る側は，行き先の Space が検証済みの記録として存在すればプロファイルの違いを許す．リンクは，今の動作のとおり規則のプロファイルで最近使った Space に開く．記録: reports/syncrecover-review-79.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 食い違う規則があっても，3 台目の受信と，招待とフレーズでの参加が止まらない．関係の無い削除があっても無くても同じ
- [ ] #2 リンクは規則のプロファイルの Space に開き，別のプロファイルの Space には開かない
- [ ] #3 食い違う規則の条件の編集，並べ替え，行き先の選び直し，削除が，ほかの Mac に届く
- [ ] #4 新しく別のプロファイルの Space を行き先にする編集は，今と同じく断る
- [ ] #5 Arc の取り込み直しで規則と行き先の Space のプロファイルが食い違った Mac が，新しいグループの作成も参加もできる．行き先は MostRecent として公開し，開く所は変わらない（決定 457）
<!-- AC:END -->
