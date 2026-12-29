---
id: TASK-314
title: 履歴の世代ファイルの失敗が続く間，使われない sessionStorage が掃除されずに増える
status: Done
assignee: []
created_date: '2026-12-28T18:28:55Z'
updated_date: '2026-12-29T09:01:13Z'
labels: []
dependencies: []
priority: low
ordinal: 320000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-310 の再レビュー（reports/session-storage-review-2-final.txt の後でよい指摘）から．code を読んだ判断で，再現はしていない．ararat_history_files.cc の Ensure と SessionIds．消せない余分なファイルが 1 つあるだけでも起きる．失敗が解消すれば，次にプロファイルを読み込む時に消える．あわせて，残る項目も扱うようになった cleanup_removed_items の名前を実態に合わせる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 余分な履歴ファイルを消せないだけの時は，掃除と ID の保存が続く
- [x] #2 ID の一覧を読めない時は，復元の対象を消さない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（history-cleanup，medium）に出した．0.0.18 の Preview には入れない

2026-12-29: 直しが届いた（9db64a1b3，Rust 1,422 合格）．データの消し方に関わるので，Claude（history-cleanup-review）がレビュー中．エンジンの試験は 0.0.18 の全検査の後

2026-12-29: レビュー（reports/history-cleanup-review-final.txt）は止める指摘なし．ただし，前からある 2 つ（一時的な読み取りの失敗で復元の対象を失う，消し切れなかった履歴が次の起動で戻る）は，データを失うか残すので，統合の前に直す（history-cleanup-2，Codex medium）

2026-12-29: 2 回目のレビュー（reports/history-cleanup-2-review-final.txt）で止める指摘 3 件（コンパイルエラー，読めない 1 つで全タブの保存と復元が止まる，読めない履歴がタブを閉じても消えない）→ history-cleanup-3（Codex medium）

2026-12-29: 止める指摘 3 件を直した（2ef25461e，構文検査は合格）．0.0.19 の束（pstack/batch-019/work）に合流し，エンジンの試験を流している．通ったらもう 1 度レビュー

2026-12-29: 最後のレビュー（reports/low-fixes-final-review-final.txt）で統合してよい．history_files_unittests 27 件合格．0.0.19 の束に合流済み

2026-12-29: sessionStorage の browser test 20 段階も合格．残り: 0.0.19 の束の全件と公開

2026-12-29: **0.0.19 の候補を実際のアプリで確かめ，この直しが持ち込んだ後退を発見**（upgrade-0019，3 回再現）: 読めない履歴が 1 つあると，次の起動でほかの全部のタブの sessionStorage が空になる．SessionIds が一覧を全部捨て，起動の処理が復元を飛ばすため → history-cleanup-4（Codex medium）．直した後にエンジンの試験とレビューをやり直す

2026-12-29: 後退の直し（558c54eea）はレビューで統合してよい．エンジンの試験を流している．upgrade-0019 の残り（消せない余分なファイル，閉じたタブ，Clear browsing data，消せない時の表示，0.0.17 と 0.0.18-preview.1 からの更新）は合格．残り: 直した後の実際のアプリでの確認

2026-12-29: 後退の直しを 0.0.19 の束に合流．history_files_unittests 27 件合格．browser test と保護された音の試験を実行中

2026-12-29: 直した候補（b382bb28b）を実際のアプリで再確認して合格（upgrade-0019b）: 読めない履歴 1 つで 3 回ともほかのタブが戻り，読めるようになると元のタブも戻る．0.0.17 と 0.0.18-preview.1 からの更新で失われた物は無し，異常終了 0．browser test と保護された音の試験も合格．残り: VM の全検査（gate069）と公開

2026-12-29 20:31: v0.0.19-preview.1（dcb095274）で Preview に公開．全検査（gate070）と公開の確認に合格
<!-- SECTION:NOTES:END -->
