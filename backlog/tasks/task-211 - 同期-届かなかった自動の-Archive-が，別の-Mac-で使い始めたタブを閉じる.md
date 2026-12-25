---
id: TASK-211
title: '同期: 届かなかった自動の Archive が，別の Mac で使い始めたタブを閉じる'
status: Done
assignee: []
created_date: '2026-12-25T00:28:02Z'
updated_date: '2026-12-25T10:20:27Z'
labels:
  - unit:stale-auto-archive-2
dependencies:
  - TASK-182
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/stale-auto-archive-2.md
priority: medium
ordinal: 217000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ある Mac の自動の Archive の送信が通信の失敗で届かず，その間に別の Mac がそのタブを選んで送ると，前の Mac は受信した後に古い Archive を署名し直して送り，使っているタブが閉じる．TASK-182 の前からある問題．Archive からは戻せる．

受信の時に署名を捨てる処理（receive.rs:656）が Clear などだけを対象にし，自動の Archive を対象にしていないため（reports/review-pacing.txt の「task に積む 1」）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 上の順で，選んで使っているタブが開いたまま残る
- [x] #2 利用者が自分で入れた Archive は，今までどおり届く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．土台は TASK-177 と 182 の版

2026-12-25: 実装が完了（ea8284f2）．受信した後，中継で成立していない自動の Archive を最新の状態で判定し直し，期限切れの物だけを送る．144 件が合格と報告．子（Claude）がレビュー中

2026-12-25: レビュー（reports/review-211.txt）で，アプリの経路で直っていることは確かめた．統合を止める指摘が 1 件: 片方のペインを閉じた分割があると，判定し直しがエラーになり，その Mac の送受信が止まり続ける．子（Codex）が直している
- 後で: まだ署名していない自動の Archive は，別の Mac が期限の設定を延ばしても取り消されない（前からある）

2026-12-25: 直した（5862718a）．再現の 3 通りが通り，106 件が合格．レビューの子が写しで確かめたのと同じ 1 行の直し．日本語の仕様書も英語とそろえた．残りは，まとめた版での全試験と統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
