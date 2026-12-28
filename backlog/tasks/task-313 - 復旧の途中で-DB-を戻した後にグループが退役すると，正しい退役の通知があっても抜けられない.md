---
id: TASK-313
title: 復旧の途中で DB を戻した後にグループが退役すると，正しい退役の通知があっても抜けられない
status: To Do
assignee: []
created_date: '2026-12-28T17:34:20Z'
labels: []
dependencies: []
priority: low
ordinal: 319000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-304/311 の再レビュー（reports/recovery-last-review-2-final.txt の指摘 1）から．中継で再現した．以前から同期していた Mac で，資格情報の保存後に DB だけを復旧前へ戻し，その後に退役した場合．403 の後の review_retirement が，sync_retirement の行が無くて失敗する．データと鍵は失わない．再現: data/recovery-retired-after-restore-probe.py．あわせて見る物: 取り消し中に pin が進むと，再試行で続けられるのに KEY_MISMATCH の文が出る．docs の「Upload なら参加要求の送信前」は，429 と 507 の後に Upload へ戻る場合を含まない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 検証済みの退役の通知があれば，この状態から取り消せる
- [ ] #2 再試行で続けられる時に，報告を求める文を出さない
<!-- AC:END -->
