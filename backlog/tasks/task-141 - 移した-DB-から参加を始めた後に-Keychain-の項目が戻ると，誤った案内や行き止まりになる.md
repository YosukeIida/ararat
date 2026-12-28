---
id: TASK-141
title: 移した DB から参加を始めた後に Keychain の項目が戻ると，誤った案内や行き止まりになる
status: Done
assignee: []
created_date: '2026-12-23T03:40:34Z'
updated_date: '2026-12-28T00:34:12Z'
labels: []
dependencies:
  - TASK-118
priority: low
ordinal: 147000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
DB だけを移した Mac で参加を始めた後に，Keychain の項目が一部だけ残るか，後から全部戻った場合の 2 件．Stable の条件（決定 274）．どちらも編集は失われない．前から残る写しの問題ではなく，17o で入った動作．

1. 参加を始めて取り消すと，名簿の証明が DB に残る．その後に pin だけが無くなると，外されていないのに「This Mac was removed from the sync group.」と出て，参加に進める．
2. 参加の途中で項目が全部戻ると「Missing signed retirement」と出て，取り消しもやり直しもできず，同期が止まる．止めているのは Swift 側の順序で，元の鍵で同期すれば正しく続く（Rust の試験で確認）．

項目は ThisDeviceOnly の data protection keychain にあり，普通の操作では戻らないと考える．**この前提は未確認．** design が VM の複製で，DB だけを移した場合と Mac 全体を戻した場合に，項目がいつ見えるかを見る．後から戻ることが見つかったら，2 は Preview の条件に上げる．

根拠: reports/syncbusy-review-2-46.md の「見つけた問題」，決定 273，274．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 「外された」と出すのは，署名済みの名簿で確認できたときだけである（決定 223）
- [x] #2 参加の途中で項目が全部戻っても，内部の英語を出さず，取り消しかやり直しで同期に戻れる
- [x] #3 どちらの場合も未送信の編集が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 直し（data/task141-first.patch と task141-rest.patch）は入れない．レビュー 2 回（reports/returned-keys-review-final.txt，returned-keys-review-2-final.txt）で，group だけが戻る，pin が保存した名簿より新しい，別のグループへの参加中，と場面を足すたびに別の行き止まりが見つかった．鍵の項目は ThisDeviceOnly で，後から戻ること自体が未確認．先に VM で確かめる: (1) DB だけを移した Mac，(2) Time Machine から Mac 全体を戻した時，(3) 移行アシスタント，で group と pin がいつ，そろって見えるか．戻らないと分かれば 2 は閉じ，1（外されていないのに This Mac was removed と出る）だけを小さく直す．戻ると分かれば，場面を状態の表にしてから作り直す

2026-12-27: Codex（sync-setup-restored）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/sync-setup-restored/work，a65ed287）．081 は今の版で修復の道があり，製品の変更なし．141 は 2 件とも再現して直した．鍵の消し方に触るのでレビュー中（sync-setup-review）．0.0.13 向け

2026-12-27: レビュー（reports/sync-setup-review-final.txt）で止める指摘 1 件: 一度置き換えた Mac が，新しいグループへの参加を続けも取り消しもできなくなる（この直しで入った後退）．使える鍵や未送信の編集が消える道は無かった．sync-setup-fix（Codex）が直している

2026-12-27: 前回の指摘 3 件を直した（ed50d9b5）．262，244，241 と合わせてレビュー中（sync-013-review）

2026-12-27: レビュー合格（reports/sync-013-review-final.txt）．0.0.13 の束（pstack/no-download-pings/work）に入れた．残り: 束の全試験，VM

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
