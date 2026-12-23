---
id: TASK-127
title: 配備の前に，staging で新しい同期を本番と同じ入口で通す
status: In Progress
assignee: []
created_date: '2026-12-22T13:23:03Z'
updated_date: '2026-12-23T05:24:39Z'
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
- [ ] #2 同じ版の Worker で，0.0.9 が使う v1 の要求も通す
- [x] #3 計測用の別名の Worker だけを対象にし，ararat-sync と ararat-sync-staging は名前の検査で止める．終わった後に Worker を消す手順がある
- [ ] #4 手元の中継で全部通る
- [x] #5 2 台が 15 秒ごとに変更を確定する形で 30 分流せる．slot の HTTP 500 が出たら，時刻，要求の種類，cf-ray，本文を残して続け，再送で回復するかまで見る
- [ ] #6 design が staging で実行し，結果を記録する
- [ ] #7 本番の今の版（commit 9505107e）で作った 0.0.9 のグループを残したまま，同じ Worker を新しい版に置き換え，同じ Mac で送受信と新しい Mac の追加が続く．手元の中継と，計測用の別名の Worker の両方
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: 手元の道具ができ，審査で差し戻し 1 件（slot 以外の失敗で試験が終わり，記録が残らない）．本番と staging の構成は変更の前と同じ．直しと，交代 → 回収 → 新しい Mac の参加の追加を，07 の版の上で行う（syncbusy-review-2-13.md）．

2026-12-23: 道具を develop に統合した（ce34a64f）．残り: #2（v1 のペアリング，除名，交代，復旧は道具に無い．範囲を design に確認中），#4（今の版で 30 分の local を 1 回．17r の統合の後），#6（design の実行）．照合は reports/syncrecover-review-52.md．

2026-12-23（決定 280）: #2 は，0.0.9 の試験 15 件を同じ版の手元の中継でもう一度流し，配備した Worker は道具の今の範囲（作成，bootstrap，manifest，blob の送受信）で確認する．本番の今の版との間で，v1 のペアリング，除名，lease，ack の処理に差があれば，その要求だけを道具に足す．#4 は 17r と TASK-142 の統合の後に 1 回流す．

2026-12-23（決定 285）: 置き換えの流れは道具に無かった．手元では，9505107e の中継で作った合成の DB を新しい中継で開き，全 21 表の一致，途中の除名の再開，追加した Mac の 6,010 件の一致を確認済み（relaydeploy-prep-3.md §3）．Cloudflare 上の置き換えは未確認なので，道具に足す．
<!-- SECTION:NOTES:END -->
