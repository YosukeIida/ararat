---
id: TASK-099
title: 同期で中継に入れるデータを項目の種類ごとに見直す材料を用意する
status: To Do
assignee: []
created_date: '2026-12-20T17:19:39Z'
updated_date: '2026-12-21T03:15:12Z'
labels:
  - sync
dependencies: []
ordinal: 105000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
オーナーが『DB に入れるデータをどうするか』を決めたい（2026-12-21）．design がオーナーと決める．同期の作り直し（TASK-101，docs/sync-redesign.md）に合わせ，記録の種類ではなく項目の種類ごとに，件数，大きさ，更新の頻度，アーカイブの増え方を材料にする．単位 1（1 回の変更の項目数 k の分布）の結果を材料に加える．単位 1 の後に進める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 項目の種類ごとに，2 台の目標の使い方での件数，1 件の大きさ，1 日の更新の回数とアーカイブの増え方が，計測とコードの根拠つきで表になっている
- [ ] #2 単位 1 の k の分布を使い，種類ごとの書き込みの行数と 2 年の保存量の見込みがある
- [ ] #3 種類ごとに，同期しない場合にほかの Mac で何が起きるか（見え方，競合，復旧）と，design がオーナーと決めるための選択肢がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
材料ができた（syncdata-1.md，t1t2）．TASK-077 a の負荷は 98% が改名の合成の負荷で，選択・訪問・題名は 0 本．種類ごとの 1 件の大きさと，計算し直す式がある．効くのは複数の変更を 1 本のログにまとめること（5 分ごとで 1 日約 230 本，今の上限で約 252 日目）．決める前に実際の使い方を種類別に数える必要がある．design に渡した（orch-to-design-syncdata-55.md）．

2026-12-21: 作り直しの設計待ちで停止（TASK-101）．オーナーの承認により同期を今の状態の保存とリアルタイムの配信に分けて作り直す．段階 0 以前の成果はそのまま残す．

2026-12-21: design の判断（design-to-orch-redesign-63.md）で中身を作り直しに合わせて直し，Blocked を解いた．単位 1 の後に進める．
<!-- SECTION:NOTES:END -->
