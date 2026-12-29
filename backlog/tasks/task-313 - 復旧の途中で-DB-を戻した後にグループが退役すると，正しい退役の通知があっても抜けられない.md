---
id: TASK-313
title: 復旧の途中で DB を戻した後にグループが退役すると，正しい退役の通知があっても抜けられない
status: Done
assignee: []
created_date: '2026-12-28T17:34:20Z'
updated_date: '2026-12-29T09:01:13Z'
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
- [x] #1 検証済みの退役の通知があれば，この状態から取り消せる
- [x] #2 再試行で続けられる時に，報告を求める文を出さない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（recovery-retired-restore，medium）に出した．0.0.18 の Preview には入れない

2026-12-29: 直しが届いた（16f2ff78e，Rust 1,643 合格）．Claude（recovery-retired-restore-review）がレビュー中．中継の試験は 0.0.18 の全件の後に親が流す

2026-12-29: レビュー（reports/recovery-retired-restore-review-final.txt）は止める指摘なし．この直しが持ち込んだ後退 1 件（退役していないグループで Cancel を押すと，元の DB に戻しても再開できない）を，統合の前に直す（recovery-retired-restore-2，Codex medium）

2026-12-29: 後退を直した（bfa467b63，Rust 1,645 合格）．最後のレビューは統合してよい．中継の試験の合格を待って 0.0.19 の束へ

2026-12-29: 関係する中継の試験 7 件が合格（retired_approval_on_restored_member を含む）．0.0.19 の束に合流．残り: 束の全件と公開

2026-12-29: 0.0.19 の束の Rust 1,649 件と中継 1,192＋1 件が合格．残り: gate069 と公開

2026-12-29 20:31: v0.0.19-preview.1（dcb095274）で Preview に公開．全検査（gate070）と公開の確認に合格
<!-- SECTION:NOTES:END -->
