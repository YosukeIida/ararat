---
id: TASK-179
title: 'Little Window: 拡張機能の一覧を，読み込みが終わった時に更新する'
status: Done
assignee: []
created_date: '2026-12-24T03:56:21Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:lw-extensions-refresh
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/lw-extensions-refresh.md
priority: low
ordinal: 185000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルを切り替えた直後に Extensions を押すと，空の一覧が出たまま埋まらない見込み．閉じてもう一度押すと出る見込み（未確認）．原因: LittleWindowController.showExtensions が，押した瞬間の extensionActions だけで一覧を作り，後の変化を受け取らない．実際に起きるかは未確認（コードを読んだ判断）．gate024 と gate025 の流し直しの phase 34 の失敗は根拠にならない．`@windows` を付けずに流し，試験用の拡張機能が無かったためで，付けて流すと 2 回とも合格した（2026-12-24）．コードは preview.23 から変わっていない．着手の前に再現を確認する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 切り替えの直後に開いた一覧に，拡張機能の読み込みの後で項目が出る
- [x] #2 拡張機能が無いプロファイルでは，無いことが分かる表示が出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
再現の確認から，実装の子（Codex）に渡した．統合は次の Preview の後

再現の試験ができた（72ea1a0c）．親が sandbox の外で流している．失敗したら同じ子に直しを頼む

実装済み（d7d6c56f）．差分は親が読んだ．親が Swift の試験を流している．統合は Preview の後

親が差分を読んだ．新しい試験を含めると，テストのプロセスが途中で終わる．親が原因を調べている．直るまで統合しない

2026-12-25: 試験の問題を直した（6db83335）．performClick が AppKit のイベント用のスレッドを起動し，その後のイベントがメインの run loop を止めて，試験のプロセスが途中で終わっていた．33 件と 50 件が最後まで流れて合格．残りは次の Preview の後の統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
