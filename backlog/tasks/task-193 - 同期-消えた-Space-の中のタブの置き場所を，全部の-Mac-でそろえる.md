---
id: TASK-193
title: '同期: 消えた Space の中のタブの置き場所を，全部の Mac でそろえる'
status: Done
assignee: []
created_date: '2026-12-24T19:06:16Z'
updated_date: '2026-12-25T11:47:59Z'
labels:
  - unit:sync-removed-space
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/sync-removed-space.md
priority: high
ordinal: 199000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ある Mac がタブを移してからその Space を削除し，別の Mac が未送信の「Archive から戻す」を後から送ると，共有のデータではタブが「消えた Space の中」に残る．

- 元の 2 台では Archive，後から参加した Mac と復旧フレーズの Mac では Today に出る．同期を重ねてもそろわない．
- 同期は止まらず，タブも消えない．
- v0.0.11-preview.1 でも同じ．TASK-172，185 が原因ではない．
- 見つけたのは乱数の 1097353．固定の試験で再現する．
- 直し: 送る側は，消えた Space の中に開いたままの行を書かない．受ける側の直し方は，フォルダの削除への影響を調べてから決める（修復は編集を書かない決まりを守る）．
- 限界: 公開済みの Preview の Mac 自身の見え方は，更新するまで直らない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1097353 の順で，元の 2 台，後から参加した Mac，復旧フレーズの Mac，手元を作り直した Mac，消えた Space を一度も受け取っていない Mac の全部で，タブが Archive に出る
- [x] #2 Preview の Mac が書いた行と，既にある行でも，#1 と同じようにそろう．Arc から取り込んだ Space でも同じ
- [x] #3 そろえたタブの復元，削除，Clear Archive が普通に動き，戻したタブはまた Archive に入らない．設計書のとおり，1 年の期限は付かない
- [x] #4 Preview の Mac と混ざっても，行の書き直しが往復せず，同期が止まらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装の子（t1x5，Codex）に渡した．次は親が中継の試験を流し，別の子がレビューする

中継の試験で既存の 8 件と新しい 1 件が失敗．別プロファイルのフォルダを消すと，Today に見えているタブが Archive に移る副作用がある．全部の結果が出てから同じ子に直しを頼む

中継の固定試験は 434 件成功，11 件失敗．6 件は操作が重ならない場合の退行．消す Mac が残ったタブの行き先も同じ送信で書く案を，同じ子に確かめさせている（envelopes/pstack/sync-removed-space-2.md）

親の再起動で子が代わった．続きを新しい子（Codex）に渡した（sync-removed-space-3.md）．次は親が中継の試験を流し，別の子がレビューする

2026-12-25: 実装が完了（556ccc43）．Claude Opus の子がレビュー中．親が中継の固定試験 450 件を流している

2026-12-25: Claude Opus のレビューで，統合を止める退行が 1 件（reports/review-193.txt）．
- 別の Mac が消したフォルダへ，開いているタブを移した直後に，Archive に出てページが閉じる．実装の子が直している（envelopes/pstack/sync-removed-space-4.md）．
- 決定どおり: 旧 Preview で親の無くなった行は，更新すると Today から Archive に移る．Preview のリリースノートに書く．

2026-12-25: レビューの退行を直した（fb3db9ba）．親が差分を読み，問題なし．中継の固定試験を流し直している．以前の一覧では，名前が途中までの 12 行のために 145 件ほどが流れていなかったので，それも流す

2026-12-25: fb3db9ba で，中継の固定試験 583 件（以前は流れていなかった 146 件を含む）が全部合格

2026-12-25: VM で，別の Mac が消したフォルダへ移した，開いているタブが，両方の Mac で Today に残り，ページも開いたままなことを確かめた

2026-12-25: develop に統合した（caf4416e）．残りは条件の照合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．#4 は未確認: 片方を preview.1 の実物にした 2 台で 1097353 の順を行い，その後の同期で中継の revision が増えないことを見る

2026-12-25: 公開した preview.1 と preview.2 の実物を混ぜて確かめた（data/mixed-preview，reports/mixed-preview.txt）．役を入れ替えて 2 巡し，どちらも両方の Mac で Archive にそろい，12 分置いても送信は 0 回．B が消えた Space を一度も受け取っていない時だけ，preview.1 では Today，preview.2 では Archive と分かれたが，送り合いは起きず，preview.2 に更新するとそろった．2 台は同じ VM の別のプロファイル
<!-- SECTION:NOTES:END -->
