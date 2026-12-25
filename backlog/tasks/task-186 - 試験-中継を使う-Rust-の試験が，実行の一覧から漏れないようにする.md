---
id: TASK-186
title: '試験: 中継を使う Rust の試験が，実行の一覧から漏れないようにする'
status: Done
assignee: []
created_date: '2026-12-24T07:04:16Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:relay-test-list
dependencies:
  - TASK-194
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/relay-test-list.md
priority: medium
ordinal: 192000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
server/scripts/rust-http.mjs の一覧に手で足す形なので，足し忘れた試験は誰も流さず，失敗にも出ない．2026-12-24 に 13 本の漏れを足した．develop の時から漏れていた 6 本（core の ack_test.rs: failing_ack_http，indivisible_unit_http，low_balance_http，paced_edits_http，periodic_ack_http，removed_signer_http）は，個別に流して成功を確認しただけで，一覧に無い．Preview の後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 上の 6 本を npm の試験が流す
- [x] #2 一覧に無い試験があると，npm の試験が名前を出して失敗する
- [x] #3 わざと外す試験は，名前と理由を 1 か所に書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 全試験でも流れない試験が 33 種類ある（reports/verify-sync-set.txt）．また，手で作った一覧で名前が途中までの行があり，145 件ほどが流れていないことに気付けなかった．0 件の実行を不合格にする

2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（88497c32）．手書きの一覧をやめ，バイナリの一覧から自動で作る．親が差分を読み，問題なし．残りは，乱数 500 種の後に検証の子が npm の全試験を流すこと

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
