---
id: TASK-189
title: '同期: 最初の送信の途中に復旧フレーズで参加した Mac に，残りのタブが後から届くことを確かめる'
status: Done
assignee: []
created_date: '2026-12-24T13:30:28Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:join-during-first-upload
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/join-during-first-upload.md
priority: medium
ordinal: 195000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
約 1.5 万件を超えるグループでは，1 日の書き込みの枠（50,000 行）のため，最初の送信が UTC の日をまたぐ．送り終わるまで 1 台目の Pair a Mac は無効だが，復旧フレーズでの参加には待ちが無い．その時に参加した Mac には，まだ送っていないタブが届いていない．後から届くことは，コードの照合だけで，実行していない（reports/large-4.md，582）．製品の動作（日をまたぐこと，Pair a Mac が無効になること）は今のままとし，既知の問題に書く．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 送信の途中に復旧フレーズで参加し，翌日の送信の後に，全件が両方の Mac でそろう試験がある
- [x] #2 参加した Mac が，その間に届いていないタブを削除として送らない
- [x] #3 次の公開の文の既知の問題に，件数の目安と待ちを書いている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．試験だけの単位

2026-12-25: 試験を 2 本足した（53540b03）．中継が要るので，乱数の後に流して確かめる

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
