---
id: TASK-149
title: 環境変数で中継の配備先が別の Worker に替わらないようにする
status: To Do
assignee: []
created_date: '2026-12-23T11:18:09Z'
updated_date: '2026-12-23T11:18:46Z'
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
- [ ] #1 cloudflare.config.ts は，mode に関係なく，Worker の名前，環境，API の接続先を替える 7 個の変数のどれかがあれば，設定の読み込みで止まる（mode なしの既定の構成と probe の構成を含む）
- [ ] #2 変数が無い時は，今の構成と試験がそのまま通り，cf dev と CI はこの 7 個の変数を使っていない
- [ ] #3 README（日英）に，止まった時の直し方，server/ に .env* が無いことの確認，出力に Overriding が出たら中止することが 1 か所にあり，本番，staging，計測の手順から参照できる
- [ ] #4 本番の配備の後に，ararat-sync の version だけが替わり，ほかの Worker の version が替わっていないことを確認した
<!-- AC:END -->
