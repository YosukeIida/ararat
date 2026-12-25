---
id: TASK-184
title: '同期: 別の Mac が Archive に入れた分割に足したペインを，Today に残す'
status: Review
assignee: []
created_date: '2026-12-24T04:19:28Z'
updated_date: '2026-12-25T02:48:13Z'
labels:
  - unit:pane-added-split-3
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/pane-added-split-3.md
priority: medium
ordinal: 190000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A が分割を Archive に入れて送り，まだ受信していない B がその分割にペインを足すと，足したペインも知らせなしに Archive に入る．旧方式と 0.0.10 では Today に出た．Archive から戻せる．2 台の操作が重なった時だけ起きる（envelope 556，審査 95）．Preview では既知の問題に書く．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 B が足したペインは，受信の後も Today に残る
- [ ] #2 A が Archive に入れたほかのペインは，Archive に入る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．土台は TASK-211 の版

2026-12-25: 実装が完了（d49b64c2）．アプリの経路で再現し，直した．足したペインは Today に残り，元のペインは Archive に残る．子（Claude）がレビュー中

2026-12-25: レビュー（reports/review-184.txt）で，統合を止める指摘が 1 件: この Mac でも同じ分割を Archive に入れた時，足したペインだけが Today に戻る．足したペインを並べ替えた時に直しが効かない件と一緒に，子（Codex）が直している
- 直さない: ペインが先に中継へ届いた後に，それを知らない Mac が分割を Archive に入れた時は，ペインも Archive に入る（前からある．戻せる）

2026-12-25: 直した（423423e0）．自分で Archive に入れた分割のペインは戻さず，並べ替えた時も Today に残る．送信待ちの編集を書き直す処理が入ったので，子（Claude）が，止まる道と，変更の大きさが見合うかも含めて確かめ直している

2026-12-25: 確かめ直し（reports/recheck-184.txt）で，統合を止める指摘が 3 件．うち 1 件は同期が止まり続ける．**送信待ちの編集を後から書き換える作りをやめ**，受信の時に普通の「移動」として記録する小さい形で作り直す（子は Codex）．製品の変更が 60 行を超えるなら見送り，既知の問題として残す（Archive から戻せる，まれな重なりのため）

2026-12-25: 作り直した（7a6eeaed）．製品の変更は 48 行，1 ファイル．前の問題を含む 11 の場面が通り，sync_http 187 件，sync::replica 158 件が合格と報告．子（Claude）がレビュー中
<!-- SECTION:NOTES:END -->
