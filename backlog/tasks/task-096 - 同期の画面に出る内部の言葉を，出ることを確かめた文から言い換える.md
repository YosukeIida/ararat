---
id: TASK-096
title: 同期の画面に出る内部の言葉を，出ることを確かめた文から言い換える
status: Done
assignee: []
created_date: '2026-12-18T07:01:59Z'
updated_date: '2026-12-28T15:43:17Z'
labels: []
dependencies:
  - TASK-214
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/sync-internal-words.md
ordinal: 102000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
復元，置き換え，リセットの経路で core と FFI から画面に届きうる文のうち design.txt に無い 24 件（replacepins-1.md）と，前に保留した 39 件（reports/syncprogress-1/design.txt）をまとめた task．design の決定（replace-design-1.md）: 画面に出る経路で実際に出ることを確かめた文から言い換え，出ないと確かめた文は一覧から外す．静的に抜いた候補を全部は言い換えない．第 2 の更新の後の単位．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 一覧の各文に，画面に出る／出ないの確認結果と根拠（試験か再現）が付く
- [x] #2 出ると確かめた文は，内部の言葉（pins，fence，incarnation，writer，roster，epoch など）を含まない文で表示される
- [x] #3 出ないと確かめた文は一覧から外れている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 画面に出る文と出ない文を分ける調査を子（DeepSeek．読むだけ）に渡した

2026-12-25: DeepSeek の調査（reports/sync-internal-words.txt）．内部の言葉を含む文 203 件: 画面に出うる 105，別の文に替わる 18，製品から届かない 69，決められない 11．
- 案（親）: 105 件を 1 つずつ言い換えない．利用者がすることで 5 つに分かれる（待つ 2，もう一度試す 11，入力か確認をやり直す 29，別の Mac で外して参加し直す 5，助けを求める 58）ので，誤りに 5 つの種類のどれかを付け，画面には種類ごとの文を 1 つずつ出す．元の文は，報告用の小さい詳細に残す
- 届かない 69 件は，ほとんどが古い同期の方式の物．TASK-214 で消えるので，先に 214 を行う
- DeepSeek の実績（8 件目，調査）: 1 回で完了．約 22 分．前の一覧の 2 つのファイルは，作業場所の外で読めなかった（指示書の書き方の誤り．次から写しを worktree に置く）

2026-12-28: Codex（medium）に出した．0.0.15 向け

2026-12-28: 実装が届いた（c0a7a8c55）．内部の言葉を含む文は，次にすることで分けた案内に替える．親が，140 件の列挙を規則 1 つに直した．残り: Swift の試験（公開前の検査の後）

2026-12-28: 0.0.15 の束（batch-015）に入れた．Swift 1,669 件合格．内部の言葉を含む文は，種類ごとの案内か，一般の案内に替わる．今後足す文も試験で守る．残り: 0.0.15 の全試験と全 VM

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
