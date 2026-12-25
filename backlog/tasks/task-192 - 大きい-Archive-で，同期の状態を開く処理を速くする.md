---
id: TASK-192
title: 大きい Archive で，同期の状態を開く処理を速くする
status: In Progress
assignee: []
created_date: '2026-12-24T18:25:50Z'
updated_date: '2026-12-25T00:27:02Z'
labels:
  - unit:sync-open-cost
  - unit:replica-open-speed
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/replica-open-speed.md
priority: medium
ordinal: 198000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Archive が大きいと，タブを 1 件消すたびに，同期の状態を DB から開き直す時間がかかる．

- 2026-12-25 の計測（release，手元）: タブ 1 件の削除は，2,000 件で約 0.3 秒，10,000 件で約 1.6 秒．v0.0.11-preview.1 でも同じ．
- 期限の件数の読み取り 1 回（10,000 件で約 1.7 秒）の約 9 割は，Replica::open．
- 削除，件数の読み取り，毎回の同期が同じ所を通る．画面は止まらないが，その間は同期が待つ．
- 読み取り専用の接続は採らない．件数の表示だけが軽くなり，削除は遅いまま残るため．
- 次の Preview の後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Replica::open の時間の内訳を測り，何が大半を占めるかを示している
- [ ] #2 10,000 件の Archive で，タブ 1 件の削除が 0.3 秒以下になる．届かない時は，理由と届いた値を記録している
- [ ] #3 開いた状態の検査を弱めず，壊れた DB の試験が今までどおり通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）
<!-- SECTION:NOTES:END -->
