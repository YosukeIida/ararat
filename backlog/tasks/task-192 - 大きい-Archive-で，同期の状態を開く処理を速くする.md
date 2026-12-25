---
id: TASK-192
title: 大きい Archive で，同期の状態を開く処理を速くする
status: Done
assignee: []
created_date: '2026-12-24T18:25:50Z'
updated_date: '2026-12-25T10:20:26Z'
labels:
  - unit:sync-open-cost
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/replica-open-warm.md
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
- [x] #1 Replica::open の時間の内訳を測り，何が大半を占めるかを示している
- [x] #2 10,000 件の Archive で，タブ 1 件の削除が 0.3 秒以下になる．届かない時は，理由と届いた値を記録している
- [x] #3 開いた状態の検査を弱めず，壊れた DB の試験が今までどおり通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（72d824d7）．1 件の削除は，10,000 件で 1.53 秒から 0.38 秒，2,000 件で 0.31 秒から 0.08 秒（中央値）．アプリを開いた後の最初の 1 回は約 1.46 秒のまま．0.3 秒に届かないのは，行の読み込みだけで約 0.31 秒かかるため．子（Claude）が，検査が弱まっていないかをレビュー中

2026-12-25: Claude Opus のレビューで，統合を止める指摘は無し（reports/review-192.txt）．改ざん，差し替え，中断の 52 通りで，前と同じエラーになる．増えるメモリは 10,000 件で 5.5 MB，100,000 件で 55 MB．
- 残り: 同期で内容が変わった直後の 1 回は約 1.5 秒のまま．続けて直す（envelopes/pstack/replica-open-warm.md．枠が空いたら DeepSeek に渡す）．
- 目標の 0.3 秒には届かないが（0.38 秒），行の読み込みだけで約 0.31 秒かかるため，この値で受け入れる

2026-12-25: 仕上げを子（DeepSeek）に渡した

2026-12-25: 仕上げが完了（852ff89e）．同期で内容が変わった直後の 1 件の削除も，10,000 件で 1.49 秒から 0.37 秒（中央値）．親が差分を読み，問題なし．残りは，まとめた版での全試験と統合
- DeepSeek の実績（5 件目）: 1 回で通った．直しは 0 回．約 43 分（計測とほかの負荷を含む）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
