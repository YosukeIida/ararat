---
id: TASK-175
title: '同期: ペアリングの確定の前に通信が切れた後，新しい Mac に次の操作を出す'
status: Done
assignee: []
created_date: '2026-12-24T02:54:58Z'
updated_date: '2026-12-25T15:58:14Z'
labels:
  - unit:pairing-next-step
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/pairing-next-step.md
priority: medium
ordinal: 181000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
両方で承認した後，グループに入る確定の前に通信が切れると，元の Mac はペアリングを中断し「create a new invitation」と案内する．新しい Mac は，通信が戻って中継に届いていても「Can’t reach the sync server…」と Retry を出したまま待ち続け，Retry では進まない（中継は 401 を返し，確定の送信を繰り返す）．Cancel Pairing の後に新しい招待で参加し直す必要があるが，画面からは分からない．VM（01b3a68c）で確認．Preview では既知の問題に手順を書く．実施は Preview の後（ロードマップの段階 3）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 通信が戻った後は，通信の失敗の文を消し，元の Mac の確定を待っていることを出す
- [x] #2 元の Mac が中断した時，または一定の時間が過ぎた時は，Cancel Pairing と新しい招待を案内する
- [x] #3 通信が短く切れただけの時は，操作なしでペアリングが続く方法があるかを調べ，結果を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（b6f2efd7）．通信が戻れば待っていることを出し，招待が無効になれば取り消しと作り直しを案内する．元の Mac が中断した直後は中継から分からないので，招待の期限（5 分）までは待つ表示になる．親が差分を読み，問題なし．Swift の試験を流している．中継を使う確認（syncinvitation，syncsettings）は乱数の後

2026-12-25: 検証の子が Swift 173 件を流して合格．残りは中継を使う確認（syncinvitation，syncsettings．乱数の後）

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．syncinvitation の画面検査は，この変更の後に流していない．次の全 VM で流す．

2026-12-26: syncinvitation の画面検査を macOS 27 と 26.4 の VM で流して合格した（data/gate028-vm-27-inv，gate028-vm-264-inv）．VM の script に suite syncinvitation を足した
<!-- SECTION:NOTES:END -->
