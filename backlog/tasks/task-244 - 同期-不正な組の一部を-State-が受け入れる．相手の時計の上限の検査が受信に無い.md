---
id: TASK-244
title: '同期: 不正な組の一部を State が受け入れる．相手の時計の上限の検査が受信に無い'
status: Done
assignee: []
created_date: '2026-12-26T05:40:39Z'
updated_date: '2026-12-28T00:34:12Z'
labels: []
dependencies: []
priority: low
ordinal: 250000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の監査（reports/old-log-audit-final.txt）で見つかった．1. 同じ commit の中で root が create，欄が put の組と，root の無い欄を受け入れる．仕様書（sync-protocol.md:240）は拒否すると定める．今の client はこの形を送らない．2. 古い経路にあった「相手の時計が中継の時刻 + 5 分以内か」の検査が，今の受信に見当たらない．仕様違反かは未確認．TASK-234 と 239 は，未来の時刻が届いた後の扱いを直した
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 を拒否する，または仕様書が動作と合う．公開済みの版が送る形を拒否しないことを確かめる
- [x] #2 2 の検査が要るかが決まっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（sync-rules-small）に出した．0.0.13 向け

2026-12-27: 不正な組を拒否する（c4cd7a17）．公開した版はどれもその形を送らない．時計の上限は，ticket の発行時刻＋5 分の検査が既にあるので追加しない．理由を仕様書に書いた．Rust 1,322 件合格．親が差分を読んだ．残り: sync-setup-fix と合わせたレビュー，中継，Swift，VM．0.0.13 向け

2026-12-27: レビュー合格（reports/sync-013-review-final.txt）．0.0.13 の束（pstack/no-download-pings/work）に入れた．残り: 束の全試験，VM

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
