---
id: TASK-263
title: 同期-消されたプロファイルへの名前の変更と，削除で隠れたリンクの規則が，共有の側に残る
status: To Do
assignee: []
created_date: '2026-12-26T17:28:47Z'
labels: []
dependencies: []
priority: low
ordinal: 269000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-256 のレビュー（reports/deleted-elsewhere-review-final.txt の「task にする物」）で見つかった．前からある．(1) プロファイルの名前の変更が送信待ちの時に，そのプロファイルの削除が届くと，消されたプロファイルの名前が共有の側へ送られる．画面には出ない．(2) 削除で隠れたリンクの規則は「Route removed」の知らせが出ず，共有の側にも残る．その Mac で Delete Data… か Keep as New Profile を選ぶと消える
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 消されたプロファイルの名前の変更が送られない
- [ ] #2 削除で隠れた規則が，共有の側から消えるか，残す理由が仕様にある
<!-- AC:END -->
