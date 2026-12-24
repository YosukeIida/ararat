---
id: TASK-127
title: 配備の前に，staging で新しい同期を本番と同じ入口で通す
status: Done
assignee: []
created_date: '2026-12-22T13:23:03Z'
updated_date: '2026-12-24T03:31:55Z'
labels: []
dependencies: []
priority: high
ordinal: 133000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
今の --staging の試験は 0.0.9 の要求（v1）だけを通す．このままだと，本番の配備の後が，新しい同期（v2）の実際の Cloudflare での最初の確認になる．TASK-126 の後に始め，TASK-118 の項目 07 の統合後に仕上げる．本番の配備の条件にする．staging での実行，資格情報，後始末は design が行う．根拠は reports/relaydeploy-prep-1.md と design-to-orch-deployprep-191.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 worker.ts を入口に，作成，参加，送受信，除名，フレーズの変更，交代から回収と新しい Mac の参加まで，復旧を通す
- [x] #2 計測用の別名の Worker だけを対象にし，ararat-sync と ararat-sync-staging は名前の検査で止める．終わった後に Worker を消す手順がある
- [x] #3 手元の中継で全部通る
- [x] #4 2 台が 15 秒ごとに変更を確定する形で 30 分流せる．slot の HTTP 500 が出たら，時刻，要求の種類，cf-ray，本文を残して続け，再送で回復するかまで見る
- [x] #5 design が staging で実行し，結果を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: 手元の道具ができ，審査で差し戻し 1 件（slot 以外の失敗で試験が終わり，記録が残らない）．本番と staging の構成は変更の前と同じ．直しと，交代 → 回収 → 新しい Mac の参加の追加を，07 の版の上で行う（syncbusy-review-2-13.md）．

2026-12-23: 道具を develop に統合した（ce34a64f）．残り: #2（v1 のペアリング，除名，交代，復旧は道具に無い．範囲を design に確認中），#4（今の版で 30 分の local を 1 回．17r の統合の後），#6（design の実行）．照合は reports/syncrecover-review-52.md．

2026-12-23（決定 280）: #2 は，0.0.9 の試験 15 件を同じ版の手元の中継でもう一度流し，配備した Worker は道具の今の範囲（作成，bootstrap，manifest，blob の送受信）で確認する．本番の今の版との間で，v1 のペアリング，除名，lease，ack の処理に差があれば，その要求だけを道具に足す．#4 は 17r と TASK-142 の統合の後に 1 回流す．

2026-12-23（決定 285）: 置き換えの流れは道具に無かった．手元では，9505107e の中継で作った合成の DB を新しい中継で開き，全 21 表の一致，途中の除名の再開，追加した Mac の 6,010 件の一致を確認済み（relaydeploy-prep-3.md §3）．Cloudflare 上の置き換えは未確認なので，道具に足す．

2026-12-24（owner の決定）: 旧方式の要求を通す項目（元の #2）と，0.0.9 のグループを残した置き換えの項目（元の #7）を条件から外した．本番のグループは 0 件で，守る対象が無い．配備の直前に数え直し，0 件でなければ止めて owner に聞く．

2026-12-24: develop の ad82de7f（中継とコアは 01b3a68c と同じ）で local と，計測用の別名の Worker（ararat-sync-rehearsal）の両方が合格．2 台が 15 秒ごとに確定し，各 240 件が収束，回収（位置 244）の後に新しい Mac が参加した．local 1,876 秒（500 は道具が注入した 1 件，2 回目で回復），Worker 1,888 秒（5xx は 0，要求の失敗 0）．以前の slot の 500 は再現しなかった．
Worker の 1 回目は，配備の約 11 秒後の POST /v1/groups が 500 で止まり，約 38 秒後の再実行から上の結果になった．反映待ちと推定するが，記録が無く断定できない（TASK-176）．本番は配備の後に 1 分以上待って確認する．
Worker は削除し，ararat-sync と ararat-sync-staging の更新時刻が前と同じことを確認した．rehearsal.mjs の delete は，対話できない端末では確認で止まるので，cf workers delete <名前> --force で消した．記録: reports/task127-run．
<!-- SECTION:NOTES:END -->
