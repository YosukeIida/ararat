---
id: TASK-224
title: 復旧の取り消しの返事を失い，Keychain の計画も失うと，同じグループに戻れない
status: To Do
assignee: []
created_date: '2026-12-25T14:44:23Z'
labels: []
dependencies: []
priority: low
ordinal: 230000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある．TASK-213 のレビュー（reports/recovery-late-add-review.txt の (b) の 2）でコードを読んで見つけた（再現は未実施）．再開で freeze の返事を受けた後，abort の返事と Keychain の計画を失うと，記録が Abort の段階の 2 要素の body で残り，verify_orphan は期限の後も「Finish the pending recovery first」を返す．TASK-220 と同じ形で，段階だけが違う（rotation_journal.rs）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 再現する試験があり，期限の後にフレーズとペアリングのどちらでも戻れる
<!-- AC:END -->
