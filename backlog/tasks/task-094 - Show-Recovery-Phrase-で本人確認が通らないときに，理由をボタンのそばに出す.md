---
id: TASK-094
title: Show Recovery Phrase で本人確認が通らないときに，理由をボタンのそばに出す
status: Done
assignee: []
created_date: '2026-12-18T06:35:27Z'
updated_date: '2026-12-25T10:06:57Z'
labels:
  - unit:recovery-phrase-auth-fix
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/recovery-phrase-auth.md
ordinal: 100000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
design の VM（第 2 の更新 991b7e56）で Show Recovery Phrase を押しても，本人確認の窓もエラーも出なかった（止まった箇所は未確定）．コードでは，認証の失敗は理由を捨てて Device authentication failed. を上部の Connection にだけ出し，応答が来ない間は何も出さない．canEvaluatePolicy の事前確認と待機の表示がない．グループの作成の後も同じ認証を通るので，作成直後に 24 語を見られないことがある（docs/sync-protocol.md は有効化の後に 24 語を表示すると書く）．調査と最小の直し方: reports/phrasevm-1.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 押すと，本人確認の窓か，確認できない理由（LAError の説明，または「この Mac では本人確認ができません」）がボタンのそばに必ず出る
- [x] #2 本人確認を待つ間は待機の表示と取り消しがあり，重ねて押しても要求は 1 つだけ
- [x] #3 作成の直後に本人確認が通らなくても，あとで同じ画面から 24 語を表示できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の VM: Show Recovery Phrase を 2 回（AX とマウス）押した後も Connection は Up to date のままで，Device authentication failed. は出なかった．認証の応答が来ていない側とみる（窓も出ていない）．直すときは，応答を待つ間の表示と取り消し，canEvaluatePolicy の結果の表示を先に入れ，診断の記録で止まる箇所を確かめる．

2026-12-25: 実装の子（Codex）に渡した．統合は次の Preview の後

2026-12-25: 実装が完了（af8a8eb6）．親が差分を読み，書き写し中に 24 語の画面が閉じうる所を直した．Swift 176 件が合格．残りは別の子のレビュー（24 語を扱うため）と VM

2026-12-25: Claude Opus のレビューで，24 語が本人確認なしで見える道は無し．統合を止める指摘が 1 件（reports/review-094.txt）: 読み込みの失敗の理由と Sync Now が出なくなった．ほかの 3 件と合わせて，新しい子（Codex）が直している（recovery-phrase-auth-fix）

2026-12-25: 指摘 4 件と，窓を閉じた後に本人確認が始まる問題を直した（a261f7e8）．親が差分を読み，問題なし．検証の子が Swift の試験を流している

2026-12-25: 検証の子が Swift 178 件を流して合格（a261f7e8）．残りは VM での画面の確認（本人確認の窓は VM で出ないことがあるので，手順は reports/recovery-phrase-auth.txt）と，次の Preview の後の統合

2026-12-25: after-sync-3 に統合．Swift の全試験は 1535 件が合格したが，094 の試験が窓を 3 つ画面に残し，後始末の検査で不合格になった．閉じる時のアニメーションが試験の中で終わらないためで，ほかの試験と同じくアニメーションを切って直した（製品は変えていない）．engine の build の後，VM の確認（envelopes/pstack/verify-vm-after-sync-3.md）

2026-12-25: 直した後の Swift の全試験 1535 件が合格し，窓も残らない

2026-12-25: engine の build が完了（after-sync-3，b707ec57）．子（Claude，VM g44）が画面を確認中

2026-12-25: VM（g44）で，待機の表示，取り消し，失敗の後の再試行，要求が 1 つだけ，成功の後に 24 語が出ることを確認（24 語は記録していない）．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
