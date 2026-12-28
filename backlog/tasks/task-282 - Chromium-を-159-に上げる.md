---
id: TASK-282
title: Chromium を 159 に上げる
status: Done
assignee: []
created_date: '2026-12-27T12:41:40Z'
updated_date: '2026-12-28T01:52:56Z'
labels:
  - unit:chromium-159
dependencies: []
priority: high
ordinal: 288000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
今は 158.0.8127.107（12 月 2 日ごろ）．安定版は 159.0.8154.112/.113（12 月 17 日）で，ungoogled-chromium にも 159.0.8154.112-1 がある．159 の最初の安定版は 12 月 8〜9 日で，docs/architecture.md の 4.9 の上限（High と Critical は 7 日以内）を過ぎている．12 月 15 日の更新だけで Critical 22 件，High 196 件の修正と報じられている（二次情報）．owner は 2026-12-27 に，必要なら最新に上げてよいと言った
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Ararat のエンジンが 159 の最新の安定版で build できる
- [x] #2 Swift，中継，Rust の全試験と全 VM（27，26.4）に合格
- [x] #3 0.0.11 か 0.0.12 からの更新で，プロファイル，Cookie，履歴，タブが残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Claude（chromium-159）に出した．第 2 の build root で行い，0.0.12 の公開は 158 のまま先に出す

2026-12-28: 159.0.8154.112 への移植，エンジンとアプリの build，手元の検査が終わった（a5b1a069．reports/chromium-159-final.txt）．158 との差で残った失敗は，ungoogled が止めている GCM の試験 2 件．unit_tests の 4 件は 158 と比べられていない．次: 0.0.13 の束に合流し，エンジンを作り直して全 VM（終了の取り消し，PiP，プロファイルの削除を特に見る）．安定版は 159.0.8154.113 が出ている見込み（ほかのアプリの版で見た．未確認）

2026-12-28: 全員向けの安定版は 159.0.8154.113（160 は 0.5% 以下の先行配布，versionhistory で確認）．engine-013 が，0.0.13 の束との合流，.113 への更新，build をしている

2026-12-28: engine-013（b9309247，Chromium 159.0.8154.113）の build と試験が終わった（reports/engine-013-final.txt）．0.0.13 の候補として全試験と全 VM を流している（gate048）

��Done にする前に，受け入れ条件ごとの証拠を確かめる

2026-12-28: #3（更新してもデータが残る）は確かめた記録が見つからない．公開後だが，VM で 0.0.12 から 0.0.13 への更新を確かめる

2026-12-28: #3 を VM 27 で確認した（reports/upgrade-data-final.txt，script は data/upgrade-0014）．0.0.12→0.0.13，0.0.13→0.0.14 の候補，0.0.12→候補を，正常終了と強制終了の 6 通り．DB の全レコード，プロファイル，Cookie，パスワード，履歴，拡張機能，localStorage，IndexedDB が一致し，Cookie とパスワードは新しい版で使えた．見ていない物: Sparkle の更新そのもの，同期を設定した状態，書き込み直後の強制終了
<!-- SECTION:NOTES:END -->
