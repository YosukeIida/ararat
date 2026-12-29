---
id: TASK-294
title: 頼んでいないのに Chromium の新しいタブのページ（chrome://newtab/）が開くことがある
status: Done
assignee: []
created_date: '2026-12-27T22:12:25Z'
updated_date: '2026-12-29T23:45:46Z'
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
- [x] #1 どの経路（拡張機能の tabs.create，Dock からの再表示，タブが無い窓など）で出るかが分かっている
- [x] #2 Add Split View と，利用者がアドレスを入れた時を除いて，このページが勝手に出ない
- [x] #3 このページが出ている時は，対応する行がサイドバーにあり，選択されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner の更新の確認の画面で，今の版は Stable 0.0.12．新しいタブのページが出たのが 0.0.12 にする前か後かは未確認

2026-12-28: Codex（stray-newtab）に出した．0.0.14 向け

2026-12-28: 直しが届いた（c567c6f28）．Chromium が既定で開く新しいタブのページを about:blank にし，サイドバーの行と合わないページを隠す．着く道の表は docs/stray-newtab.ja.md．owner の画面で起きた道は未確定（有力: 拡張機能の URL なしの tabs.create，popup からの ⌘T の転送）．ページを隠す条件を Claude がレビュー中（stray-newtab-review）．残り: Swift，エンジンの build，VM

2026-12-28: レビューで止める 1 件: 行の ID を受け取り損ねた普通のページが，空白のまま戻らない．ページを隠す変更をやめ，ID を渡し直す形と，新しいタブを置き換える拡張機能を通す形に直している（stray-newtab-2，Codex medium）

2026-12-28: 作り直した直しが届いた（0f4eb1758）．ページを隠す変更はやめ，渡し損ねた行の ID を再送する．新しいタブを置き換える拡張機能と，明示した URL は今までどおり．0.0.14 の束（batch-014）に入れた．残り: Swift，エンジンの build，VM（ext-windows の prepare-hidden ほか）

2026-12-28: VM 27 の対象の項目（gate054，37 件）に合格．残り: 0.0.14 の全検査（27，26.4）

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格

2026-12-30: 新しいタブが勝手に開く道の 1 つを code で確認した．popup（Little Window を含む）の New Tab を，Chromium が同じプロファイルのタブ付きの窓へ転送していた．TASK-332 で直した（0.0.22）．owner の画面がこの道だったかは未確定
<!-- SECTION:NOTES:END -->
