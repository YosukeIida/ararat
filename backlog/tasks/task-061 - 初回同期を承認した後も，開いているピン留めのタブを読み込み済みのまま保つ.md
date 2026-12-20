---
id: TASK-061
title: 初回同期を承認した後も，開いているピン留めのタブを読み込み済みのまま保つ
status: Done
assignee: []
created_date: '2026-12-17T00:30:05Z'
updated_date: '2026-12-17T05:00:36Z'
labels: []
dependencies: []
ordinal: 67000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
初回同期を承認すると，プロファイルの論理 ID が変わる．開いたままのページの行は，ID が変わったために Unloaded になる（core/ararat-core/src/sync/records.rs:655）．その状態で ⌘W を押すと，ページだけでなくピン留めのタブがアーカイブされ，同期でほかの Mac のピン留めも消えると読める．お気に入りと分割は，エラーになって閉じない．そのページを選び直すと元に戻る．TASK-049 の 3 回目の審査で見つかった（addedprofile-review-3.md）．049 の前からある不具合で，実験は core と FFI までである．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 初回同期の承認の後，開いていたページの行が読み込み済みのままで，⌘W がページだけを閉じ，ピン留めが残る
- [x] #2 お気に入りと分割も，承認の後に閉じられる
- [x] #3 保存先のフォルダが変わったタブは，これまでどおりページを閉じて Unloaded になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design が Stable の条件に決めた（addedprofile-design-5.md）．名前の変更，移動，終了，再開，自動アーカイブ，音とピクチャーインピクチャーの操作も確かめる．指示は syncopen-implementation-1.md（branch は fix/sync-open-pages）で，先に空いた実装の席に渡す．

t1t4 が始めた（syncopen-implementation-2-1.md）．

修正が届いた（syncopen-1.md の先頭，snapshot af220950）．保存先のフォルダが同じなら，受信や復旧の後も読み込み済みのまま保つ．審査待ち（syncopen-review-3.md）．

審査で承認（syncopen-review-3.md，snapshot af220950）．私の全件の試験も通った（core と FFI 757，Swift 1,304 と 8，失敗 0）．TASK-049 と一緒に載せ替えて commit する．審査席の訂正: コードを読んだ限り，Unloaded のピン留めをアーカイブしていたのは ⌘W ではなく，行とペインの操作である．

TASK-049 と一緒に origin/fix/sync-added-profile に push した（36b894c5）．

develop に取り込まれた（merge 1f73d093，engine e9b1bef3）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の確認に通った（addedprofile-design-6.md）．未確認: ウィンドウの移動，Peek，Picture in Picture，ダウンロードの最中，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
