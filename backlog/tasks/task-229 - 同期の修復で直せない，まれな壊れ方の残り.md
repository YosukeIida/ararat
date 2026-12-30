---
id: TASK-229
title: 同期の修復で直せない，まれな壊れ方の残り
status: Done
assignee: []
created_date: '2026-12-25T19:32:21Z'
updated_date: '2026-12-30T04:13:35Z'
labels: []
dependencies: []
priority: low
ordinal: 235000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-146 の設計とレビュー（reports/local-damage-repair-review-final.txt の (b) の 2，3，5，reports/local-damage-design-final.txt の「この案で戻れない行」）で見つかった，今も行き止まりか再起動が要る壊れ方．どれもまれで，タブは残る．1. 保存の途中（slot 1）と outbox の破損が重なる．2. SQLite のファイル自体の破損（database disk image is malformed）．3. Clear Archive の待ちがある時に image が壊れると，再起動するまで修復の操作が出ない．4. Keychain の復旧の計画かペアリングの記録の JSON の破損．5. 署名鍵が 1 bit だけ違う資格情報
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 それぞれ，画面の操作で戻れるか，戻れない理由と案内が画面に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: 調査（reports/repair-leftovers-final.txt）．5 件とも条件つきで残っている．3（Clear Archive の待ちと image の破損）は診断の結果を失う所だけを直す（worker repair-clear-archive）．2 のうち起動できない場合は別の task にした．1 と 5 は，鍵か未送信の操作を消す修復を出す条件が増えるので，直す時は別の系統のレビューを通す．4 は案内だけで足りる（読めない計画を強制で取り消すと，登録済みの鍵を失いうる）．起きる頻度は分かっていない

2026-12-30: 3（Clear Archive）の直しと，1，2（同期の分），4，5 の案内を batch-022 に入れた（9593cf455，8d3413e6b）．修復を出す条件と，鍵や操作を消す条件は変えていない．残りは束の Swift の試験と全検査

2026-12-30: 全検査（gate074）に合格し，develop に統合（e88effab6）．0.0.22 Preview で公開中

2026-12-30: 0.0.22 Preview（v0.0.22-preview.1，e88effab6）で公開した
<!-- SECTION:NOTES:END -->
