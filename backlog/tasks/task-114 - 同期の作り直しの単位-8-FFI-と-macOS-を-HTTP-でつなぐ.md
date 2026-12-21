---
id: TASK-114
title: '同期の作り直しの単位 8: FFI と macOS を HTTP でつなぐ'
status: In Progress
assignee: []
created_date: '2026-12-21T15:16:14Z'
updated_date: '2026-12-21T16:23:18Z'
labels: []
dependencies:
  - TASK-112
  - TASK-113
ordinal: 120000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 8．単位 7 の Rust の transport と store を FFI から呼び，macOS の同期を v2 の中継につなぐ．初めて 2 台で通る単位で，検証用の配備先で CPU，削除を含む課金行数，証明長，待ち順の公平性，再試行時間を測る（計測は TASK-113 の道具と design の staging）．ACK の送信（単位 9 の Mac 側），再設定と分岐の表示（単位 10），送信間隔と上限の表示（単位 13），旧経路の削除（単位 14）は範囲の外．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 単位 7 の Replica を FFI から使い，Swift のバインディングを再生成している
- [ ] #2 macOS の同期の設定と編集の送受信が v2 の中継を通り，手元の workerd で 2 台の送受信を試験している
- [ ] #3 旧経路の試験と Swift の試験がすべて通る
- [ ] #4 design の VM 確認で 2 台が同期する
- [ ] #5 staging での計測（CPU，課金行数，証明長，公平性，再試行時間）を design が記録している
- [ ] #6 製品のコードが旧 FFI 関数に届かないことを check-conventions.py の規則で検査している
- [ ] #7 作成から 30 日以上たち floor が revision 1 を越えたグループへの参加が成功する試験がある
- [ ] #8 v2 のグループの Settings › Sync に除名，交代，復旧，旧 held edit の破棄，旧リセットのボタンが無いことを試験している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: t1vc に計画（syncffi-0.md）を頼んだ．範囲（v1 の経路の扱い，単位 8 で v2 にする設定の流れ）は design が決めてから実装する．

2026-12-22: 計画ができた（syncffi-0.md）．作成，追加，初回の統合，送受信を v2 に．design に旧経路（案 A / B），参加側の初期 head の渡し方，無効にする操作を確認中．

2026-12-22: design の決定（design-to-orch-ffi-76.md）．(1) 旧経路は案 A，製品のコードが旧 FFI に届かないことを check-conventions.py の規則で示す．(2) 参加側の起点はスポンサーの検証済みの今の pin（epoch，revision，manifest のハッシュ）．revision 1 から証明をたどると，回収が始まった 30 日以上前のグループで必ず止まるため．(3) 後の単位の操作は v2 のグループで隠し，単位 12 まで Preview を出さない．t1vc は計測の道具の仕上げの後に 8A から実装する．

2026-12-22: t1vc が 8A の実装を始めた．

2026-12-22: 8A ができた（syncffi-1.md）．Rust 1,195 件，Swift 1,389 件，規約が成功．NewBase の後の名簿の更新は 8C，旧 API の検査は Swift の移行の段，periodic_sync は単位 9 の統合後．t1vd の審査待ち（単位 9 の後）．t1vc は 8B に進む．

2026-12-22: 8B ができた（syncffi-2.md）．Rust 181 件，workerd の 400 タブの中断・再開，Swift 1,390 件，規約が成功．8A は変えていない．審査は 8A と合わせて t1vd が行う．t1vc は 8C に進む（中継の変更が要るなら先に知らせる）．
<!-- SECTION:NOTES:END -->
