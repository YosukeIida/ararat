---
id: TASK-025
title: 同期の作成と廃止をオフラインで署名する運用者ツールを作る
status: Done
assignee: []
created_date: '2026-12-14T05:00:46Z'
updated_date: '2026-12-14T05:10:11Z'
labels:
  - unit:syncoperator
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sync-production.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/syncoperator-1.md
ordinal: 31000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期の作成と廃止をオフラインで署名する運用者ツールを作る．本番には接続しない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 発行した証明をコアで検証し，不一致，鍵の漏えいと上書きの負例を確認する．日英手順を用意する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
一時鍵による作成と廃止2形式の証明をサーバーの検証器で確認．

TASK-025 feat/sync-operator-tool 46dfe6d4 を push 済み．review 承認．一時鍵で作成・廃止2形式の証明を Rust と Worker 側で検証．鍵は0600，新規のみ．日英 docs あり．TASK-024 と先に合わせた Rust は613件成功，1件既定除外． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
鍵の生成，作成・廃止の署名，確認と異常系の検査，日英手順を統合．Rust と Worker で証明を検証（315b4a50）．
<!-- SECTION:FINAL_SUMMARY:END -->
