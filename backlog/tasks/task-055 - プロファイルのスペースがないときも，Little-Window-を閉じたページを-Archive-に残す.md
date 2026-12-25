---
id: TASK-055
title: プロファイルのスペースがないときも，Little Window を閉じたページを Archive に残す
status: In Progress
assignee: []
created_date: '2026-12-16T21:31:14Z'
updated_date: '2026-12-25T02:28:09Z'
labels:
  - unit:local-archive-paths
  - unit:little-window-no-space
dependencies:
  - TASK-194
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/little-window-no-space.md
ordinal: 61000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Little Window を閉じると，ページは Archive に保存される（docs/architecture.md:217）．しかし，そのプロファイルにスペースが 1 つもないと，保存に失敗し（core/ararat-core/src/edit.rs:1050〜1056 の no space for Little Window profile），ページが失われる．同期していなくても，スペースのないプロファイルで起きる．TASK-046 の分析（syncempty-1.md）で，コードから見つかった．実機では確かめていない．
同期を案内する Stable の条件にはしない（syncempty-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 スペースのないプロファイルの Little Window を閉じると，ページが Archive に残る
- [ ] #2 そのプロファイルにスペースを作ると，ページを復元できる
- [ ] #3 同期中の別の Mac でも，同じページが Archive に届く
- [ ] #4 docs/architecture.md の記述と動作が一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した
<!-- SECTION:NOTES:END -->
