---
id: TASK-198
title: 65 件以上の Clear Archive で，分割のペインが Today に戻る
status: Done
assignee: []
created_date: '2026-12-24T20:42:34Z'
updated_date: '2026-12-25T10:20:27Z'
labels:
  - unit:clear-large-split
  - unit:clear-large-split-test
dependencies:
  - TASK-194
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/clear-large-split.md
priority: medium
ordinal: 204000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Archive に 62〜63 件のタブと 2 ペインの分割を 1 つ置き，まとめて Clear Archive をすると，ペインが 1〜2 枚 Today に戻る．TASK-193 の前からある問題．

確認済み
- core の再現で，65 件なら 1 枚，66 件なら 2 枚が戻る（reports/review-193.txt の指摘 3）．
- 64 件ごとに分けて送る時（replica.rs:486），分割の本体がペインより先に消えるため．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 65 件，66 件，129 件の Clear Archive で，消した分割のペインがどの Mac でも戻らない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）．削除を変えるので，後で別の子がレビューする

2026-12-25: 実装が完了（94c10078）．削除を木の深い順に送る．入れ子のフォルダでも同じ原因の問題があり，一緒に直した．子（Claude）がレビュー中．中継の試験は乱数 500 種の後

2026-12-25: Claude Opus のレビューで，統合を止める指摘は無し（reports/review-198.txt）．アプリの経路でも直しの効果を再現で確認．2 万件の並べ替えは 28〜208 ms（debug）．残りは中継の試験（large_clear_split_after_lost_reply．乱数の後）．
- 限界: 更新の前に確定して送り終えていない 65 件以上の Clear は，その 1 回だけ古い順で送られる（コードの判断）．
- ほかの指摘は TASK-206

2026-12-25: アプリの経路で 64 件の境界をまたぐ試験と，仕様書の文の直しを子（DeepSeek）に渡した．製品のコードは変えない

2026-12-25: 試験と文書の仕上げが完了（68b3fe13）．アプリの経路で 64 件の境界をまたぎ，並べ替えを外すと失敗する．sync_http の clear_ 21 件，archive_ 28 件が合格．中継の試験が残り
- DeepSeek の実績（4 件目）: 1 回で通った．直しは 0 回

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
