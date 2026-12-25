---
id: TASK-206
title: 'Clear Archive: 期限だけで Archive と判定される分割と，複数の分割がまたぐ場合の試験'
status: In Progress
assignee: []
created_date: '2026-12-25T00:01:14Z'
updated_date: '2026-12-25T00:41:47Z'
labels:
  - unit:clear-expired-split
dependencies:
  - TASK-198
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/clear-expired-split.md
priority: low
ordinal: 212000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
共有の状態ではまだアーカイブされていない，期限切れの分割を 65 件以上の Clear に含めると，ペインが対象から外れて残る．core の API を直接呼ぶ再現だけで起き，アプリの操作では届かない見込み．docs は，期限だけで表示した行も Clear の対象と書いている．

直しの案（未検証）: send.rs:759 の除外から，ほかの Clear の項目を外す．根拠と再現は reports/review-198.txt，review-198-probe.rs．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 上の並びで，分割とペインが 3 つとも消える
- [ ] #2 複数の分割や兄弟のペインが 64 件の境界をまたぐ試験が，アプリの経路（capture_clear）を通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（OpenCode Go の DeepSeek V4.1 Flash 1214 max）に渡した．土台は TASK-198 の版．削除に関わるので，後で別の子がレビューする
<!-- SECTION:NOTES:END -->
