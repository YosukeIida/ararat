---
id: TASK-078
title: 同期中の Arc の取り込みが，別の Mac の編集を失わせにくくする
status: Done
assignee: []
created_date: '2026-12-17T12:53:50Z'
updated_date: '2026-12-27T16:38:55Z'
labels: []
dependencies: []
priority: low
ordinal: 84000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中に，2 台が互いを受け取る前に同じ Arc のデータを取り込むと，同じ ID の項目が 2 回作られ，負けた側の作成の後にした名前や場所の変更が消える（タブは残る）．世代の規則は変えない（design の決定，synckeys-design-3.md）．取り込みの直前に受信が最後まで終わったことを確かめてから始め，オフラインなら，先に取り込んだ Mac の編集が失われ得ることを知らせる．端末の中だけの変更である．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同期中の取り込みは，受信が最後まで終わってから始まる
- [x] #2 オフラインのときは，失われ得るものを知らせてから，オーナーが選べる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（import-race）に出した．0.0.12 向け

2026-12-27: 直しが届いた（3b91da12．docs/reviews/2026-12-27-import-race.ja.md）．0.0.12 の束に入った．残り: Swift の試験，VM

2026-12-27: 0.0.12 の候補の VM（data/gate038-hand/result.md）で合格．残り: 公開前の全 VM

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
