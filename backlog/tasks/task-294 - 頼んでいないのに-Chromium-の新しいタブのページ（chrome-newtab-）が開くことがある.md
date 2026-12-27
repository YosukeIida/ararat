---
id: TASK-294
title: 頼んでいないのに Chromium の新しいタブのページ（chrome://newtab/）が開くことがある
status: In Progress
assignee: []
created_date: '2026-12-27T22:12:25Z'
updated_date: '2026-12-27T22:29:30Z'
labels: []
dependencies: []
priority: medium
ordinal: 300000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の報告（2026-12-28，画面の写しあり）: 新しいタブを開く時に，たまに Chromium の新しいタブのページ（よく見るサイトの丸いアイコンだけの画面）が出る．写しでは，URL の欄が空で，見えている範囲のサイドバーに選択中の行が無い．設計では ⌘T は command bar を開き，このページを出すのは Add Split View の新しい側だけ（docs/architecture.md，edit.rs の NEW_TAB_PAGE）．
画面が出たのは MacBook の Ararat（owner，2026-12-28）．版と，直前の操作は未確認．

別の記録: Mac Studio の Stable の workspace.sqlite の journal に，2026-12-09 18:49:10 に作られた chrome://newtab/ のタブが 1 件ある（seq 1145〜1146）．前後に Split の行が無いので，Add Split View ではなく，Chromium か拡張機能が作ったタブを取り込んだものと見ている．今回の画面と同じ原因かは分からない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 どの経路（拡張機能の tabs.create，Dock からの再表示，タブが無い窓など）で出るかが分かっている
- [ ] #2 Add Split View と，利用者がアドレスを入れた時を除いて，このページが勝手に出ない
- [ ] #3 このページが出ている時は，対応する行がサイドバーにあり，選択されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner の更新の確認の画面で，今の版は Stable 0.0.12．新しいタブのページが出たのが 0.0.12 にする前か後かは未確認

2026-12-28: Codex（stray-newtab）に出した．0.0.14 向け
<!-- SECTION:NOTES:END -->
