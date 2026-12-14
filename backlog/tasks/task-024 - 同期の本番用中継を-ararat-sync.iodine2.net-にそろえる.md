---
id: TASK-024
title: 同期の本番用中継を ararat-sync.iodine2.net にそろえる
status: Done
assignee: []
created_date: '2026-12-14T05:00:45Z'
updated_date: '2026-12-14T05:35:02Z'
labels:
  - unit:syncprod
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sync-production.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/syncprod-1.md
ordinal: 30000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期の本番用中継を ararat-sync.iodine2.net にそろえる．本番には接続しない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 旧ホスト参照がなく，server，Rust sync，Swift とトークンなしの本番用ローカル検査が通る．
- [x] #2 Settings で世代と運用者公開鍵をパディングなしの base64url で入力・表示し，手動の変換をなくす．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
cf dev と dry-run 起動を確認．アプリ・サーバーの形式と設定を照合中．

TASK-024 fix/sync-production 34b3af00（315b4a50 の上）push 済み，review 承認．両 OS で syncsettings をお願いします．本番 namespace 3/4 に分離．npm test，Rust 613，Swift，build，トークンなし dry-run，dev，Miniflare 本番 origin 200，旧ホスト0件．TASK-025 は Done． design の確認と統合待ち．

9zzzh と 9zzzi で両 OS とも終了22件と syncsettings が合格．27 の最初の試行は VM 用の npm 依存が未導入で検査前に停止．npm ci --offline 後，同じビルドで合格した．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
本番用 origin と設定を統一し，世代と運用者公開鍵の入力・表示をパディングなしの base64url に変更．両 OS 各23件合格．本番未デプロイ（fb1e80f2）．
<!-- SECTION:FINAL_SUMMARY:END -->
