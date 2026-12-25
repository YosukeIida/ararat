---
id: TASK-197
title: タブが無い窓から，新しい窓とプライベートの窓が開かない
status: Done
assignee: []
created_date: '2026-12-24T20:28:49Z'
updated_date: '2026-12-25T11:47:59Z'
labels:
  - unit:empty-window-tabs-fix
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/empty-window-new-window.md
priority: medium
ordinal: 203000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
タブが 1 つも無い窓が前面の時，File > New Window，New Incognito Window，⇧⌘N が何も起こさない．タブがあれば両方開く．

確認済み
- 77519318（今の develop と製品の部分は同じ）の macOS 27 の VM，新しいプロファイルで 4 回以上再現．

未確認
- 原因と，公開済みの版でも起きるか．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 タブが無い窓が前面でも，メニューとキーの両方で，通常の窓とプライベートの窓が開く
- [x] #2 タブがある時の動作は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 実装の子（Codex）に渡した．統合は次の Preview の後

2026-12-25: 原因は，選択中のタブが無い時に Chromium がコマンドを実行せず成功を返すこと．Open File，Delete Browsing Data，Name Window，Downloads，Extensions，Task Manager も同じ原因なので一緒に直した（0d153c02）．親が差分を読み，問題なし．残りは engine の build と VM

2026-12-25: engine の build で patch がコンパイルできなかった（C++ のファイルで NSWindow を使っていた）．新しい子（Codex）に直しを渡した（envelopes/pstack/empty-window-build-fix.md，branch pstack/empty-window-build-fix/work）

2026-12-25: patch のコンパイルエラーを直した（9833d830）．検証の子が Swift 19 件を流して合格．残りは engine の build と VM

2026-12-25: VM で新しい窓とプライベートの窓は合格．Delete Browsing Data，Downloads，Extensions はタブが選ばれず本文が空のまま．検査 empty は phase 21 で時間切れ．新しい子（Codex）が直している

2026-12-25: 直した（e2feba11）．画面が空の間は選択中のタブを伝えない処理が原因．検査 empty は，検査中に窓が表示されないことを見落としていた．親が差分を読み，問題なし．次は engine の build と VM

直しと Swift の試験は済み．engine の build の後，検証の子が VM で見直す

2026-12-25: macOS 27 の VM の再確認で全項目が合格（reports/verify-vm-after-preview-2.txt，画像は data/afterpreview2-hand）．残りは次の Preview の後の統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．

2026-12-25: 公開済みの preview.1 と preview.2 では，タブが無い窓からプライベートの窓が開かないことを VM の実物で確認した．直しは develop に入っている（次の Preview から）
<!-- SECTION:NOTES:END -->
