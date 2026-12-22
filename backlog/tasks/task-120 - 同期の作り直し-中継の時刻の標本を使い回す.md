---
id: TASK-120
title: '同期の作り直し: 中継の時刻の標本を使い回す'
status: Done
assignee: []
created_date: '2026-12-21T21:22:49Z'
updated_date: '2026-12-22T07:14:09Z'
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
- [x] #1 同じ検査（再招待 → 導入）で，/v1/time が Mac 1 台あたり 2 件以下，送信元の合計がどの 1 分でも 70 件以下
- [x] #2 編集やタブを捨てる判断，期限の判断，証拠として保存する標本では，時刻を取得し直す
- [x] #3 中継が 401 を返したら標本を捨てて 1 回だけ取得し，署名し直して 1 回だけ再送する．commit の成否不明の照合の規則は変えない
- [x] #4 標本の寿命，再起動，連続時計の逆行，401 での取り直しが 1 回だけであること，世代が違う標本を使わないことの試験がある
- [x] #5 設計書の §6 の時刻取得の件数と合計を，日英とも実装に合わせて直す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 114 件は，招待する側と参加する側の 2 台の合計の推計（t1vc）．

2026-12-22: t1vc が開始．worktree synctime，TASK-122 の実装の上に重ねている（synctime-implementation-1.md）．

2026-12-22: 時刻の取得の規則を改めた（design-to-orch-time-119.md）: 接続の標本を取得して保存するのは，定期確認で ACK を送る回，最初の導入，再設定の完了時だけ．手元の「最後に追い付いた時刻」は最大 5 分古くなるが，design が許容した．

2026-12-22: 実装 1 が終わった（synctime-1.md，refs/orch/synctime-1）．再招待から導入までの同じ検査で，時刻の取得は 59 件から 2 件，2 台の合計の連続 60 秒の最大は 76 件から 37 件．review-2 が審査 1 を開始．

2026-12-22: 審査 1 は差し戻し（synctime-review-1.md）．承認待ちの 401 のたびに参加側が時刻を取得し直し，1 台 3 件になる．401 の規則を design に確認中（orch-to-design-time401-127.md）．直しは t1vc が syncpaceui の上で行い，差分を分けて保存する．

2026-12-22: 401 で取得し直した標本が有効な間（最長 5 分）は，次の 401 では取得も再送もしない（design-to-orch-time401-128.md）．承認から導入までが 5 分以内なら 1 台 2 件以下，それより長ければ 5 分ごとに 1 件まで．直しは synctime-implementation-2.md（t1vc）．

2026-12-22: 401 の表示を 403 と分ける（design-to-orch-text401-129.md）．Rust や時刻の直しと一緒に t1vc が行う．

2026-12-22: 件数の条件: 承認から導入まで（5 分以内）は 1 台 2 件以下，再招待から導入までは 3 件以下，合計は 1 分 70 件以下（design-to-orch-count-131.md）．

2026-12-22: 審査 1 の直しができた（synctime-2.md）．時刻の取得は承認から 2 件，再招待から 3 件，2 台の合計の連続 60 秒の最大は 56 件．TASK-122 の直した版の上に載せた（refs/orch/synctime-2）．審査 2 は review-2（synctime-review-2-2.md）．

2026-12-22: 審査 2 で受理（synctime-review-2.md）．件数は承認から 2 件，再招待から 3 件（導入の完了まで）．検査に導入の完了の印を足す．5 分を超える待ちは 5 分ごとに 2 件まで増える．TASK-122 が develop に入った後に載せ直して push する．

2026-12-22: 統合の前に，2 台の乱数の試験を新しい種で 500 本流し，失敗 0 を確認する（design-to-orch-random-139.md）．

2026-12-22: syncnotice の上に載せ替えた（synctime-5.md，refs/orch/synctime-5）．載せ替えの審査と，orchestrator の試験を進めている．

2026-12-22: 載せ替えの審査は受理，乱数の 500 本は失敗 0．branch feat/sync-time-sample を push し，統合を依頼した（orch-to-design-synctime-157.md）．

2026-12-22: 完了条件 1 は，design-to-orch-count-131.md の条件（承認から導入まで 2 件以下，再招待から 3 件以下，合計は 1 分 70 件以下）で満たしたと判定した．実測は 2 件，3 件，58 件．

2026-12-22: develop に統合した（38a292a4）．
<!-- SECTION:NOTES:END -->
