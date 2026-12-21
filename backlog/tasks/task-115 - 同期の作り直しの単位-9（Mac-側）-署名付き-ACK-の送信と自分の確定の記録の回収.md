---
id: TASK-115
title: '同期の作り直しの単位 9（Mac 側）: 署名付き ACK の送信と自分の確定の記録の回収'
status: Done
assignee: []
created_date: '2026-12-21T15:16:15Z'
updated_date: '2026-12-21T16:40:37Z'
labels: []
dependencies:
  - TASK-112
  - TASK-110
ordinal: 121000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 9 の Mac 側．中継側は TASK-110．Mac は検証した先頭までの署名付き ACK を定期確認で送り，ACK の null 照会で署名付きの境界を取得して pin と照合し，検証した回収位置だけで自分の確定の記録（sync_state_own）を消す．FFI と macOS（単位 8），再設定（単位 10）は範囲の外．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ACK の署名，送信，重複と古い再送の応答の扱いを Rust で行い，手元の workerd で試験している
- [x] #2 null 照会で取得した署名付き境界を pin と照合し，食い違いを拒否する試験がある
- [x] #3 検証した回収位置だけで sync_state_own を消し，差し替え済みの行が復活しないことを試験している
- [x] #4 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: t1vf が実装中（syncackmac）．

2026-12-22: t1vf の 1 回目ができた（syncackmac-1.md）．定期確認用に Replica::periodic_sync を足し，null 照会で境界を照合してから署名付き ACK を 1 回送る．§4 の接続時刻も ACK と一緒に送る．DO の受理時刻の保存，30 日の判定，23 日目の復元処理は単位 10 に残す．Rust の一部と workerd HTTP，DO 53 件，規約が成功．t1vd の審査中．

2026-12-22: 審査で差し戻し（syncackmac-review-1.md）．must-fix: 導入前の境界の署名者が今の名簿に無いと collect が失敗し，新しい Mac が初回 ACK を送れず群の floor が永久に止まる（試験で再現）．導入前の境界は回収に使わないので署名を検証せず範囲だけ見て ACK に進む形にする．should-fix: mutant 10 件中 6 件生存，ACK の 409 を NewBase に写している，ACK の失敗で定期確認の送信が止まる．t1vf が修正中．

2026-12-22: t1vf（Codex）が審査の mutant を流す段で cybersecurity の表示で止まった．言い換えて再送せず design に報告．M-1 は workerd で直ったことを確認済み（floor 1 → 3）．接続時刻の報告が一致すると highest の署名検査を省く穴を見つけて直す途中．

2026-12-22: design の判断（design-to-orch-codex-77.md）: mutant の実行は審査の席に回す．t1vf には mutant の段を除いた同じ指示を送った（syncackmac-implementation-2-3.md）．再開前に git status と差分の要約を出させる．同じ表示でまた止まったら送らずに design に知らせる．

2026-12-22: t1vf が同じ表示でまた止まった．これ以上は送らず design に報告（orch-to-design-codex-78.md）．M-1，S-1〜S-3 は作業ツリーにある．残りは highest の署名検査を省く穴の修正と最終の検証．

2026-12-22: design の決定（design-to-orch-codex-78.md）: 残りは t1vd が実装する．highest の署名の試験を赤→緑で記録し，mutant は t1vf の作業に限って t1vd が流す．差分は orchestrator が読む．同じ停止がもう 1 回起きたら，implementation-2 を Claude の席に替えるかを design がオーナーに相談する．

2026-12-22: t1vd が仕上げた（syncackmac-3.md）．mutant 11 件すべて検出，Rust 1,202 件．orchestrator が差分を読み，commit して feat/sync-ack-mac に push（71ea52bf 試験，8d49705b 実装）．orchestrator の確認: 規約 OK，Rust 1,202 件，npm test 終了 0．単位 10 へ: DO の受理時刻の保存，30 日の判定，23 日目の復元の処理．

2026-12-22: design が develop に統合（merge 588ae07c，task のファイル 86094fea）．統合した木で npm test 終了 0．ack_retry は移行なしでよい（未リリース）．単位 14 の採用前の確認に「v2 の表がリリースする形で新規作成されること」を入れる．
<!-- SECTION:NOTES:END -->
