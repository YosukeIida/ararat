---
id: TASK-084
title: 同期中のタブ選択の書き込みを 16 ms 以内にする
status: Done
assignee: []
created_date: '2026-12-17T16:43:08Z'
updated_date: '2026-12-25T18:31:17Z'
labels:
  - unit:selection-write-fast
dependencies:
  - TASK-074
priority: medium
ordinal: 90000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-074 から分けた（design の決定，2026-12-18）．Stable の後に行う．固定の直前に capture は変えない．出発点（archiveview-1.md，a47448a6 の上）: 4,000 タブ（Archive 3,000，Today 1,000），同期済み，模擬の中継からチェックポイントを受信した状態で 2 タブを交互に選び，write_confirmed が 33.75 ms（33.11〜35.07）．同期なしは 0.10 ms．未送信の編集が残る状態（全タブが Today）では 77.96 ms．原因は，sync/store.rs の capture が書き込みの前後で全体を読み，比べるためである．2 回目の読み込みを省く試作（syncfreeze-1）で約 25 ms．次の候補は，選択だけの編集（Window と LastSelected）に限り，対象の差分だけを作る方法．時刻の補正，未送信の編集の結合，新しい版の記録の検査を共用する必要がある．計測のコードは archiveview-1/ の settled.sh と write.sh．書き込みは直列キューで行うので，続くクリックが待つことがある（審査で確認中）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 4,000 タブ，同期済みの上の条件で，タブの選択の書き込みが 16 ms 以内で終わる
- [x] #2 編集の取り込みの結果が，全体を比べる今の方法と，乱数の試験で常に一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 症状は今の方式にもある．★ 選択のたびに，全件の読み込み 2 回，全件の書き出し 2 回，全キーの比較 1 回が走る（sync/store.rs の write，replica.rs の capture と changes）．33.75 ms は古い方式の値なので測り直す．一歩目は，Window と LastSelected だけの編集で全件の読み込みを省く道

2026-12-26: 選択だけの書き込みで全件を読まない道を子（DeepSeek，selection-write-fast）に渡した

2026-12-26: 直しが届いた（selection-write-fast，1a372afb，DeepSeek が 1 回で完了．製品 73 行）．4,000 タブでの選択の書き込みの中央値が 48.2 ms → 0.36 ms（release，負荷平均 25 の状態で前後とも計測）．乱数 20 種で，送る編集，順，保存の行が前の道と一致．親が差分を読んだ．まとめて全試験を流す

2026-12-26: develop に統合した．Rust 1523，中継 988，単体 157，乱数 1098600 から 40 種が合格
<!-- SECTION:NOTES:END -->
