---
id: TASK-201
title: 同期の作り直しが失敗し続ける時に，要求を繰り返さず，失敗を表示する
status: Done
assignee: []
created_date: '2026-12-24T23:48:39Z'
updated_date: '2026-12-25T10:20:27Z'
labels:
  - unit:reset-retry-limit
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/reset-retry-limit.md
priority: medium
ordinal: 207000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
タブが約 6,000 を超え，中継が壊れた応答を返し続けると，失敗の文が出ず，毎分 48 回の要求が続く（計算では 1 台で 1 日約 69,000 回）．取り直しを始めた印を DB に残していないため．出どころは TASK-159 の決定 488．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 壊れた応答が続くと，待ちの後に繰り返しが止まり，失敗の文が出る．正しい応答に戻れば，利用者の操作なしか，画面の操作 1 つで再開する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（782fd1f1）．取り直しは 1 回まで，その後は 5 分から最長 6 時間まで待ちを延ばし，失敗の文を出す．再起動しても数え直さない．Swift の試験を流している．中継の試験は乱数の後

2026-12-25: 検証の子が Swift 173 件を流して合格．残りは中継の試験（乱数の後）

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
