---
id: TASK-167
title: 参加し直すたびに，消えたプロファイルの Archive のタブが複製されないようにする
status: Done
assignee: []
created_date: '2026-12-23T23:53:02Z'
updated_date: '2026-12-25T10:20:25Z'
labels:
  - unit:rejoin-archive-copies-2
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/rejoin-archive-copies-2.md
priority: medium
ordinal: 173000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの削除と，別の Mac でのそのプロファイルへの追加が重なると，タブはどの Mac でも Archive に入るが，共有側の記録は live のまま残る．その Mac がグループから外れて参加し直すと，参加の確認が手元の Archive と共有側の live を比べて別の物と判断し，タブを複製する．参加し直すたびに増える．失われるタブと停止は無い．TASK-131 の乱数の試験で見つかった（40 種中 19 種）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この形で何度参加し直しても，タブの数が増えない
- [x] #2 元のタブと，手元だけの編集が失われない
- [x] #3 乱数の試験の合格の条件を，タブの数の一致に戻す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: design の決定（design-to-orch-484.md）．Stable の条件．直す案（未実装，15〜25 行）: 比べる時の共有側だけを，修復した後の配置にする（initial.rs の参加の確認）．全部の参加が通る所なので，Preview の直前には変えない．Preview の既知の問題に載せる．

2026-12-25: 子（Codex）に渡した．土台は TASK-203 の版

2026-12-25: 実装が完了（73669baa）．前に同じグループで共有した記録がある時だけ，同じタブとみなす．core 178 件，sync_initial 60 件，FFI 78 件が合格と報告．子（Claude）がレビュー中．中継の試験 random_retired_profile が残り

2026-12-25: レビュー（reports/review-167.txt）で，タブを黙って失う道は無かった．統合を止める指摘が 1 件: 参加の確認の途中で「復元できなかったタブ」の知らせを OK で閉じると，何度承認しても確定できない．フォルダと分割の中のタブは，まだ参加し直すたびに増える．両方を続けて直す（envelopes/pstack/rejoin-archive-copies-2.md．書く枠が空いたら最初に出す）

2026-12-25: 直しを子（Codex）に渡した

2026-12-25: 直した（22d4c08f）．知らせを閉じても確定でき，フォルダと分割の中のタブも，3 回参加し直して 2 件のまま（前は 4→6→8）．子（Claude）が同じ再現で確かめ直している

2026-12-25: 確かめ直し（reports/recheck-167.txt）で，統合を止める指摘は無し．12,456 通りで，新しくタブを失う場合も，参加が止まる場合も 0 件．次のまとまり（after-sync-2）に入れた．条件を守る試験を子（DeepSeek）が足している
- 前からある: 消えていないプロファイルで，共有側のフォルダか分割の行だけが消えた時は，参加し直すたびに中のタブが増える

2026-12-25: 条件を守る試験を足した（rejoin-guard-tests，f0194538）．7 つのうち 6 つは，外すと失敗する．残る 1 つ（どの Space にも属さない）は，その前の修復で必ず成り立つので試験を作らない．まとまりに入れるのは，調査が終わってから
- DeepSeek の実績（7 件目）: 1 回で通った．直しは 0 回．約 21 分

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
