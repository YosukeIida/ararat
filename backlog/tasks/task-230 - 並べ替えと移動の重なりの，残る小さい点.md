---
id: TASK-230
title: 並べ替えと移動の重なりの，残る小さい点
status: Done
assignee: []
created_date: '2026-12-25T21:23:06Z'
updated_date: '2026-12-26T01:11:10Z'
labels:
  - unit:reorder-leftovers
dependencies: []
priority: medium
ordinal: 236000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-227 のレビュー（reports/reorder-keeps-move-review-final.txt の (b)）で見つかった．1. 相手が入れたフォルダや分割を，自分が 1 回の同期で消し，同じタブを並べ替えると，タブは Today に残るが，自分の並びが失われる（send.rs の rebased_edit が，自分の未送信の削除を見ていない．docs/sync-protocol.md:78 の例外に反する）．2. 自分がタブを動かして元へ戻した編集が，送信の前に 1 つにまとまると並べ替えとみなされ，相手の移動が優先される．間に受信があると自分の場所が優先される．どちらを正とするかを規則に書く．3. docs/sync-protocol.md:199 の「後の側が勝つ」が今の動作と違う．4. 非同期の Store::write が断られると，断られた行が残り，後の保存も失敗する（今は届く道が無い）．5. 前からある: 保留中の復元に相手の削除が重なると，未送信が 1 件残り続ける（10 組）．再現の道具は data/task214/review-227-matrix.rs
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 の並びが残る．直す前に失敗する試験がある
- [ ] #2 2 の規則が仕様書（日英）に書かれ，受信の時機で結果が変わらない
- [x] #3 3 の記述が今の動作と合う
- [ ] #4 5 の原因が分かり，未送信が残り続けない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（DeepSeek，reorder-leftovers）に渡した．2 の規則は親が決めた: 送信の前に動かして同じ親へ戻した編集は，親を変えていない編集として扱い，相手の移動が残る

2026-12-26: 1〜3 の直しが届いた（reorder-leftovers，f9e4446a，c181b9da，4085a566）．総当たり 4,944 組で食い違いと停止は 0，変わった 83 組は全部，動かして戻した規則で説明できる．5（保留中の復元と相手の削除）は不具合ではない: 開いているページを守るために作り直したタブが，長すぎる題名を引き継いで保留になる．題名を短くすると送られる．レビューは TASK-233 とまとめて行う

2026-12-26: develop に統合した．レビュー（reports/reorder-cycle-review-final.txt）で，輪 344 通りと乱数 1,537 通りに食い違いと停止は 0．古い期待の試験 1 件は親が直した．残る点は TASK-237
<!-- SECTION:NOTES:END -->
