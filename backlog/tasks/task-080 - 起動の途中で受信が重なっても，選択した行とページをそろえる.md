---
id: TASK-080
title: 起動の途中で受信が重なっても，選択した行とページをそろえる
status: Done
assignee: []
created_date: '2026-12-17T14:38:40Z'
updated_date: '2026-12-27T06:35:53Z'
labels:
  - unit:startup-receive-core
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
- [x] #1 起動の途中でアーカイブと削除をまとめて受信しても，見ていた行が 1 回だけ残る
- [x] #2 起動時の復元中に行が置き換わっても，復元の後に新しい行のページが読み込まれる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．1 の条件は，今の方式の open_page.rs にも同じ形で残っている

2026-12-25: 直した（ef2b01ad）．起動の直後，選んだタブがまだ Unloaded の間に削除を受信しても，ページが 1 件だけ残って選ばれる．復元かタブの受け渡しの途中に届いた読み込みの知らせは，覚えておいて完了の後に 1 回読み込む．core 160 件が合格と報告．Swift を流す

2026-12-25: レビュー（reports/review-080.txt）に従い，core の 2 行だけを入れる（startup-receive-core，503021d1）．中継の試験 open_page 39 件が合格．起動の復元の処理（Swift）の変更は入れない: 毎回通る道を変え，2 つの窓が同じページを選ぶ時に片方が空になる問題を新しく作り，元の問題は再現されていない
- 残る問題: 復元の途中に受信が重なると，行は残って選ばれるが，クリックするまでページが空のことがある．また，復元中に別のタブを押すと，復元が終わらない道がある（前からある．コードからの判断）

��るのは #2: 復元の途中に行が置き換わると，クリックするまでページが空のことがある

2026-12-27: 閉じる．残りの #2 は TASK-260（e409caf0）で直り，VM で 3 回合格した．根拠: reports/board-triage-final.txt
<!-- SECTION:NOTES:END -->
