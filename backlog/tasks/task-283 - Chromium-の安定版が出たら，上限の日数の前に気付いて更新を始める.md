---
id: TASK-283
title: Chromium の安定版が出たら，上限の日数の前に気付いて更新を始める
status: Done
assignee: []
created_date: '2026-12-27T12:41:42Z'
updated_date: '2026-12-28T07:51:24Z'
labels: []
dependencies:
  - TASK-282
priority: medium
ordinal: 289000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
159 の安定版が出てから 2 週間以上，更新を始めていなかった（owner の指摘，2026-12-27）．engine/scripts/release-watch はあるが，誰も動かしていない．Chrome は 2 週ごとに版が変わるとの指摘もある
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 新しい安定版と，その中の High と Critical の修正に，1 日以内に気付く
- [x] #2 気付いた時に，優先度の高い task ができる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: 前提の誤りが分かった．見張りは毎日動き，issue を 5 件作っていたが，誰も読んでいなかった．先行配布の 160 も同じ重さで出る．Codex（stable-watch，medium）に出した

2026-12-28: 直しが届いた（0df082bba）．全員向けの版と先行配布を分け，High と Critical の数を出し，1 日 2 回，owner に通知する．AGENTS.md に，セッションの始めと日次の全試験で流す決まりを足した．実物で確認: 今は遅れ 0，158 のピンなら 26 日・High 491・Critical 50 で終了 10．0.0.14 の束に入れた．workflow は main から動くので，効くのは 0.0.14 の公開の後．残り: 公開後に workflow を 1 回動かして確かめ，issue #1〜#5 を閉じる

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格
<!-- SECTION:NOTES:END -->
