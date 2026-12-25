---
id: TASK-203
title: 同じリンクの規則がある時に，参加の確認で「このMac」を選ぶと止まる
status: Done
assignee: []
created_date: '2026-12-24T23:48:42Z'
updated_date: '2026-12-25T10:06:57Z'
labels:
  - unit:join-same-rule
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/join-same-rule.md
priority: low
ordinal: 209000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
グループと手元に同じ行き先の規則があり，持ち主のプロファイルだけが違うと起きる．「共有」を選べば参加できる．試験は DB に直接書いて起こしており，画面の操作で起きるかは未確認（initial.rs:661）．直しの案は reports/syncbusy-review-2-87/suggest.patch．出どころは TASK-159 の決定 491．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 どちらを選んでも参加できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（OpenCode Go の DeepSeek V4.1 Flash 1214 max）に渡した．owner の指示で，難しくない実装をこのモデルに任せる最初の 1 件

2026-12-25: 実装が完了（bfbb590c．製品は 1 か所）．所要は約 14 分．新しい試験を含む 138 件が合格．画面では，同期する前の Mac で Arc を取り込み直した時に起こり得る．親が差分を読み，問題なし．別の子（Claude）が確かめている

2026-12-25: 別の子（Claude）が，直しの前後を 2,016 通り比べて確かめた（reports/verify-203.txt）．止まっていた 122 通りが全部通り，新しく止まる場合は無い．指定した 118 件が合格．仕様書の文も合わせた．残りは統合．
- 変わる動き: 手元の規則と行き先の Space が別のプロファイルの時，66 通りで，規則の行き先が「最近の Space」に変わる（うち 26 通りは質問が 1 つ増える）．データは失わず，今の規則の扱いと合うので，このままにする

DeepSeek の実績（1 件目）: 1 回で通った．直しは 0 回．約 14 分．製品 1 か所．別の子の確認で，文書の文を 2 か所だけ親が直した

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
