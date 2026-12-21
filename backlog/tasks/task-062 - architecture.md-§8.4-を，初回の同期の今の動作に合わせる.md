---
id: TASK-062
title: architecture.md §8.4 を，初回の同期の今の動作に合わせる
status: Done
assignee: []
created_date: '2026-12-17T03:27:34Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: low
ordinal: 68000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/architecture.md と .ja.md の §8.4 が，TASK-045 の後のコードと 2 か所で違う．sync-protocol.md の 189 行と 191 行が正しい．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 §8.4 が，スペースの対応付けは ID の一致と，空の Space の自動の対応付けだけだと日英で述べる
- [x] #2 §8.4 が，端末だけに残せるのは分割の外のタブ，規則，設定だけだと日英で述べる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
もう 1 か所ある（afterstable-1.md）: Library の説明では，一覧と Clear Archive の対象は現在のプロファイルに限られる．実装では，退役したプロファイルの行も，代わりの表示先の一覧と一括削除に含める．文書を実装に合わせる．

t1t2 が着手（archdocs-implementation-1.md）．

t1t2 が日英の architecture の 2 か所をコードに合わせた（archdocs-1.md，7434f7cd）．審査は afterstable-review-1.md と一緒に行う．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．§8.4 の日英は審査（afterstable-review-1.md）で確かめた．
<!-- SECTION:NOTES:END -->
