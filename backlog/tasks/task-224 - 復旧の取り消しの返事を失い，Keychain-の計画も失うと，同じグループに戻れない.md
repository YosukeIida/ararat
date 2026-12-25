---
id: TASK-224
title: 復旧の取り消しの返事を失い，Keychain の計画も失うと，同じグループに戻れない
status: Done
assignee: []
created_date: '2026-12-25T14:44:23Z'
updated_date: '2026-12-25T16:28:18Z'
labels:
  - unit:orphan-abort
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
- [x] #1 再現する試験があり，期限の後にフレーズとペアリングのどちらでも戻れる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 再現した（試験 orphan_recovery_abort）．親が 1 条件を足して直した．子（Claude）がレビュー中

2026-12-26: レビューは合格（reports/orphan-abort-review.txt）．全試験を流している

2026-12-26: develop に統合した．合わせた版で Rust 1508，中継 980，単体 157，乱数 1098400 から 40 種が合格．VM は次の全 VM で確認する

2026-12-26: 条件の「ペアリングでも戻れる」は，統合の時点では試験が無かった．orphan_pair_abort と orphan_pair_freeze を足し，合格と，直しを外すと失敗することを確認した
<!-- SECTION:NOTES:END -->
