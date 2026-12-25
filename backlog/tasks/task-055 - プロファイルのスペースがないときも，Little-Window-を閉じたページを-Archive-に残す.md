---
id: TASK-055
title: プロファイルのスペースがないときも，Little Window を閉じたページを Archive に残す
status: Done
assignee: []
created_date: '2026-12-16T21:31:14Z'
updated_date: '2026-12-25T10:06:57Z'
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
- [x] #1 スペースのないプロファイルの Little Window を閉じると，ページが Archive に残る
- [x] #2 そのプロファイルにスペースを作ると，ページを復元できる
- [x] #3 同期中の別の Mac でも，同じページが Archive に届く
- [x] #4 docs/architecture.md の記述と動作が一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した

2026-12-25: 直した（187ab927）．画面の操作だけで起きた: Little Window を開いたまま，そのプロファイルの最後の Space を削除して閉じる．今は Archive に残り，同じプロファイルに Space を作ると戻せる．保存に失敗した時は URL を知らせる．Rust 157 件が合格と報告．Swift を流している

2026-12-25: Swift 160 件が合格．合格の条件は Rust の試験（閉じる，Space を作って戻す，別の Mac への同期）と文書で満たした．残りは，まとまりに入れて全試験と統合

2026-12-25: VM（g44）でも，Archive に残り，同じプロファイルに Space を作ると戻せることを確認．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
