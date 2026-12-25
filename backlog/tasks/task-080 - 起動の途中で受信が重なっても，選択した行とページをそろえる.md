---
id: TASK-080
title: 起動の途中で受信が重なっても，選択した行とページをそろえる
status: Review
assignee: []
created_date: '2026-12-17T14:38:40Z'
updated_date: '2026-12-25T02:38:37Z'
labels:
  - unit:startup-receive
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/startup-receive.md
priority: low
ordinal: 86000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-063 の直しの審査で見つかった小さい 2 点（pacepush-review-1.md の nit）．1: 起動直後，選択したタブがまだ Unloaded の間に，アーカイブと削除をまとめて受信すると，見ていた行が残らない（store.rs の restore_selected．Open に加えて Unloaded も対象にする案）．2: 起動時の復元中やタブの受け渡し中に，受信で行が置き換わると，読み込みの通知が捨てられ，クリックするまでページが空になる（EngineAdapter.swift の loadSelectionAfterSync．コードの読解だけで，再現はしていない）．どちらも起動時の狭い間だけに起きる．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 起動の途中でアーカイブと削除をまとめて受信しても，見ていた行が 1 回だけ残る
- [ ] #2 起動時の復元中に行が置き換わっても，復元の後に新しい行のページが読み込まれる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．1 の条件は，今の方式の open_page.rs にも同じ形で残っている

2026-12-25: 直した（ef2b01ad）．起動の直後，選んだタブがまだ Unloaded の間に削除を受信しても，ページが 1 件だけ残って選ばれる．復元かタブの受け渡しの途中に届いた読み込みの知らせは，覚えておいて完了の後に 1 回読み込む．core 160 件が合格と報告．Swift を流す
<!-- SECTION:NOTES:END -->
