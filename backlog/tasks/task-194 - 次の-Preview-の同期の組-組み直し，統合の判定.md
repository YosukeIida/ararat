---
id: TASK-194
title: '次の Preview の同期の組: 組み直し，統合の判定'
status: In Progress
assignee: []
created_date: '2026-12-24T19:38:19Z'
updated_date: '2026-12-24T21:01:33Z'
labels:
  - unit:sync-bundle
dependencies:
  - TASK-193
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/pstack-handover-orchestrator.md
priority: high
ordinal: 200000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 172，185，空の分割，193，104 の #3 は別々の ref にあり，合わせた 1 つの commit での試験がまだ無い
なぜ: 同じファイルを変えるので，別々に合格しても合わせると壊れることがある
終わり: 決めた順に組み直した commit が全部の判定に合格し，develop に入っている
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 172，185，空の分割（split-check-3 を含む），193，104 の #3 の順で，試験，実装，文書の commit に分かれている
- [ ] #2 乱数 1096000〜1096499 の 500 種で失敗 0
- [ ] #3 Rust，npm，Swift，20,000 タブの全試験で失敗 0
- [ ] #4 期限の案内が，VM で Archive を開いた時に出る
- [ ] #5 develop に統合されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: develop の上に決めた順で組み直した（pstack/sync-set/work，558ed240）．104 の差分は元と行数まで一致．
- core の tests/archive.rs の 2 件が，空の分割の変更から失敗していた．試験データに空の分割が残っていたためで，試験の commit で直した．
- 次: 1097353 を 5 回，1097480〜1097519，Rust と npm の全試験（judge.sh で順に流す）→ Swift，2 万タブ，1096000〜1096499 → VM
<!-- SECTION:NOTES:END -->
