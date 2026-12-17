---
id: TASK-063
title: 別の Mac でアーカイブや削除をしたタブのページが，この Mac で行のないまま残らないようにする
status: To Do
assignee: []
created_date: '2026-12-17T04:08:12Z'
updated_date: '2026-12-17T04:55:47Z'
labels: []
dependencies: []
priority: high
ordinal: 69000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
受信でタブがアーカイブまたは削除されても，開いていたページは，同じウィンドウのエンジンが次の通知を送るまで閉じない．その間は行のないページが読み込まれたままで，音も鳴り続けうる．TASK-041 の VM の確認で見つかり，t1t2 が core と FFI の試験で確かめた．TASK-049 と 061 を入れても残る．Stable の条件にするかは design に確認中．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 別の Mac がタブ，分割，フォルダをアーカイブまたは削除すると，受信した時点で，この Mac の対応するページが閉じる
- [ ] #2 音を鳴らしているページも，受信の後に鳴り続けない
- [ ] #3 閉じたページのタブが，この操作でもう一度アーカイブや変更をされない
- [ ] #4 同期が有効なときも，期限切れで Archive に移ったタブのページが，その時点で閉じる．どこかのウィンドウで選択中のタブは閉じない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の決定（pageleak-design-1.md）: Stable の条件にする．受信した時点で閉じる．音，通話，入力途中でも同じ．担当は t1t4 で，今の載せ替えの後（pageleak-implementation-2-1.md）．自動アーカイブは保存も送信もされないので，別の Mac で選択中のタブを閉じない（コードの読解）．同期が有効な Mac では，期限切れで Archive に移ったタブのページも閉じない．これを含めるかは design に確認中（orch-to-design-pageleak-2.md）．

design の決定: 同期が有効な Mac での期限切れも，このタスクで直す．保存も送信もしない．

t1t4 が実装を始めた．

t1t4 が実装した（pageleak-1.md，snapshot 0cc71652）．試験と審査を待っている．完全に削除された選択中のタブの扱いを design に確認中（orch-to-design-pageleak-3.md）．

design の決定: 完全に削除された選択中のタブは，元のページを閉じ，新しい ID の行で読み込み直す（今の実装のまま）．sync-protocol.md §7 に日英で書き足した（snapshot b3efc7c1）．

全試験が通った．審査を待っている．
<!-- SECTION:NOTES:END -->
