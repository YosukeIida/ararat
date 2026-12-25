---
id: TASK-095
title: バックアップから戻した Mac の置き換えの画面の文を，利用者の言葉にする
status: Done
assignee: []
created_date: '2026-12-18T07:01:58Z'
updated_date: '2026-12-25T10:20:24Z'
labels:
  - unit:restored-mac-text
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/restored-mac-text.md
ordinal: 101000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
replacepins-1.md の画面案を design が採った（replace-design-1.md）．入れる文は 3 つだけ: 通常の見出しと本文（Restore sync on this Mac / This Mac was restored from a backup. It can’t send edits yet. Review the change to reconnect this Mac, then choose how to merge your workspaces.），確認中の Checking sync history…，確認済みの履歴に届かない時の文（Ararat couldn’t verify all the changes this Mac had already seen. Sync is paused. Keep your backup and check your latest edits on another Mac before continuing.）．旧版向けの文は入れない．Previous device ID と New device ID の全文は確認画面だけに出す．置き換えが止まる退行の直し（replacepins-2）とは別の単位．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 写しを戻した Mac の見出しと本文が上の文になり，内部の言葉が出ない
- [x] #2 置き換えの確認中は Checking sync history… が出る
- [x] #3 確認済みの履歴に届かないときは上の文で止まり，送信しない
- [x] #4 端末 ID の全文は確認画面だけに出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．土台は Preview の後の同期の仕事をまとめた版（after-sync）

2026-12-25: 見出しと「Checking sync history…」は入った（6117a838）．通常の本文は，今は無い操作を案内する then choose how to merge your workspaces. を外し，This Mac was restored from a backup. It can’t send edits yet. Review the replacement to reconnect this Mac. にする（親の判断．ownerに報告）．履歴が足りない時は，誤りの種類を 1 つ足して見分ける

2026-12-25: 仕上げが完了（6154f0e6）．確認済みの履歴に届かない時の種類 ReplacementHistoryNotCovered を足した．Rust 265 件が合格．残りは Swift の試験と，画面の確認

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．#1 の文は，今は無い操作の案内を外した形（SyncDeviceReview.swift:168）で満たす．
<!-- SECTION:NOTES:END -->
