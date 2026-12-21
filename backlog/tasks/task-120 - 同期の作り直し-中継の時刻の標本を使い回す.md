---
id: TASK-120
title: '同期の作り直し: 中継の時刻の標本を使い回す'
status: In Progress
assignee: []
created_date: '2026-12-21T21:22:49Z'
updated_date: '2026-12-21T23:30:17Z'
labels: []
dependencies:
  - TASK-114
ordinal: 126000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ペアリングが送信元別の上限（毎分 120）に近い．再招待 → 導入の検査で同じ分に 121 件，うち GET /v1/time が 64 件だった（t1vc，2026-12-22）．design の決定は design-to-orch-time-98.md: sync/clock.rs の Sample（寿命 5 分）を，中継の origin と世代ごとにメモリに 1 つ持ち，要求の署名時刻を標本から求める．上限の引き上げと /v1/time の別枠は，要求数が減らないので採らない．順序は，単位 8 の統合 → この単位 → 単位 10 の FFI と画面 → 2 台の VM の確認．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 同じ検査（再招待 → 導入）で，/v1/time が Mac 1 台あたり 2 件以下，送信元の合計がどの 1 分でも 70 件以下
- [ ] #2 編集やタブを捨てる判断，期限の判断，証拠として保存する標本では，時刻を取得し直す
- [ ] #3 中継が 401 を返したら標本を捨てて 1 回だけ取得し，署名し直して 1 回だけ再送する．commit の成否不明の照合の規則は変えない
- [ ] #4 標本の寿命，再起動，連続時計の逆行，401 での取り直しが 1 回だけであること，世代が違う標本を使わないことの試験がある
- [ ] #5 設計書の §6 の時刻取得の件数と合計を，日英とも実装に合わせて直す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 114 件は，招待する側と参加する側の 2 台の合計の推計（t1vc）．

2026-12-22: t1vc が開始．worktree synctime，TASK-122 の実装の上に重ねている（synctime-implementation-1.md）．

2026-12-22: 時刻の取得の規則を改めた（design-to-orch-time-119.md）: 接続の標本を取得して保存するのは，定期確認で ACK を送る回，最初の導入，再設定の完了時だけ．手元の「最後に追い付いた時刻」は最大 5 分古くなるが，design が許容した．
<!-- SECTION:NOTES:END -->
