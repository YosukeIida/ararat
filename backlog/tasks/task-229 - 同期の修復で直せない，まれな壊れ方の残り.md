---
id: TASK-229
title: 同期の修復で直せない，まれな壊れ方の残り
status: To Do
assignee: []
created_date: '2026-12-25T19:32:21Z'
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
- [ ] #1 それぞれ，画面の操作で戻れるか，戻れない理由と案内が画面に出る
<!-- AC:END -->
