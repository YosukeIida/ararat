---
id: TASK-126
title: 取り込み中の「Next send at」に，実際に送れる時刻を出す
status: Done
assignee: []
created_date: '2026-12-22T09:52:57Z'
updated_date: '2026-12-22T14:20:16Z'
labels: []
dependencies: []
ordinal: 132000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
VM の確認（syncfull-vm.md の指摘 1，3）で見つかった．取り込みの最後の 31 件で，「Next send at」が 1:29:44，1:30:00，1:30:16 と 16 秒ずつ延び，実際の送信は 1:30:18 だった．1 分あたりの要求数の上限（48 回）を待つ間に，次の定期の受信の時刻を出している疑い（原因は未確認）．171 と TASK-125 の後に行う．Preview の条件にはしない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 原因を実測で確かめ，1 分あたりの上限で待つ間は，実際に送れる時刻を出す．時刻が来るまで表示が延びない
- [x] #2 「Dismiss All」のヒントが，全部の通知を閉じることを述べる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 直した版（refs/orch/syncwait-2）を再審査中．参加側で待ちが切れてから数秒 Retry の文が出る点も含む．

2026-12-22: 審査 2-7 で受理，統合を依頼（847e24e5）．残る条件: 1 分の枠が残り少ない送信に，5 分ごとの ACK が重なると，表示が一度延びる（固定時計の例で 9 秒後から 57 秒後）．送信の時刻は変わらない．順序を変えると ACK の側の確認がもう一度要るので，直さない（design の決定 198）．

2026-12-22: 9326f0fc で統合．Rust 1,423，npm 154 と 144，乱数 500 seed が失敗 0．
<!-- SECTION:NOTES:END -->
