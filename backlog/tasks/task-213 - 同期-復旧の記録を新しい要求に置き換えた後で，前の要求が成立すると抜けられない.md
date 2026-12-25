---
id: TASK-213
title: '同期: 復旧の記録を新しい要求に置き換えた後で，前の要求が成立すると抜けられない'
status: To Do
assignee: []
created_date: '2026-12-25T01:01:45Z'
updated_date: '2026-12-25T11:31:55Z'
labels: []
dependencies:
  - TASK-138
priority: low
ordinal: 219000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある．TASK-138 のレビュー（reports/review-138.txt の 3）で core の試験で再現した．(1) 新しい要求も参加だけの時: 再開のたびに need a new preview approval で失敗し，取り消しもできない．(2) 端末を外す要求で，freeze の前に成立した時: 中継が 403 を返し，再開も取り消しも失敗する．前の要求が後から成立できるのは，署名の時刻から 120 秒以内だけ．編集は失われない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 2 つの場合とも，画面の操作だけで同期に戻れる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 今も起きるかと直し方の調査を子（DeepSeek．読むだけ．recovery-deadends）に渡した
<!-- SECTION:NOTES:END -->
