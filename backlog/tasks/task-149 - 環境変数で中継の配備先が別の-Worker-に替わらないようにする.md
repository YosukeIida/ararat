---
id: TASK-149
title: 環境変数で中継の配備先が別の Worker に替わらないようにする
status: Done
assignee: []
created_date: '2026-12-23T11:18:09Z'
updated_date: '2026-12-24T09:01:29Z'
labels: []
dependencies: []
priority: high
ordinal: 155000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 312）．順序: TASK-127 の置き換えの手順の統合の後，TASK-127 の計測の配備と本番の配備の前．

cf 1.1.0 は，環境変数 CLOUDFLARE_CI_OVERRIDE_WORKER_NAME があると，構成の名前を捨てて，その名前の Worker に配備する．
手順 2 で照合する worker.config.json には置き換える前の名前が残り，気付けるのは画面の警告 1 行だけ．
本番の配備で別の Worker を書き換えることも，別の構成の配備で本番の Worker を書き換えることも起き得る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 cloudflare.config.ts は，mode に関係なく，Worker の名前，環境，API の接続先を替える 7 個の変数のどれかがあれば，設定の読み込みで止まる（mode なしの既定の構成と probe の構成を含む）
- [x] #2 変数が無い時は，今の構成と試験がそのまま通り，cf dev と CI はこの 7 個の変数を使っていない
- [x] #3 README（日英）に，止まった時の直し方，server/ に .env* が無いことの確認，出力に Overriding が出たら中止することが 1 か所にあり，本番，staging，計測の手順から参照できる
- [x] #4 本番の配備の後に，ararat-sync の version だけが替わり，ほかの Worker の version が替わっていないことを確認した
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: develop に統合（c71d3f3d）．npm は成功 575，失敗 0．#1: 16 通りの mode と道具の 11 操作で，値ありと空文字の両方が止まる．#2: 開発サーバーと試験が今までどおり動き，README，script，CI に 7 個の変数の利用が無い．#3: 日英の README の 1 か所に書き，計測，リハーサル，staging，本番から参照する．cf deploy --prebuilt は構成を読まず検査を通らないので，README で禁じた．#4 は本番の配備の後に確かめる．

2026-12-24: 本番に d569ec37 を配備した（版 b8b2b41f-55da-488c-aec6-3dd1ab8cdcd3，前は f364c8d9，直前のグループ 0）．Worker の一覧で更新時刻が替わったのは ararat-sync だけ．配備後の spread，reject-v2，reject-v1，パスの確認はすべて期待どおり．
<!-- SECTION:NOTES:END -->
