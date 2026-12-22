---
id: TASK-114
title: '同期の作り直しの単位 8: FFI と macOS を HTTP でつなぐ'
status: Done
assignee: []
created_date: '2026-12-21T15:16:14Z'
updated_date: '2026-12-22T09:52:57Z'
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
- [x] #1 単位 7 の Replica を FFI から使い，Swift のバインディングを再生成している
- [x] #2 macOS の同期の設定と編集の送受信が v2 の中継を通り，手元の workerd で 2 台の送受信を試験している
- [x] #3 旧経路の試験と Swift の試験がすべて通る
- [x] #4 design の VM 確認で 2 台が同期する
- [x] #5 staging での計測（CPU，課金行数，証明長，公平性，再試行時間）を design が記録している
- [x] #6 製品のコードが旧 FFI 関数に届かないことを check-conventions.py の規則で検査している
- [x] #7 作成から 30 日以上たち floor が revision 1 を越えたグループへの参加が成功する試験がある
- [x] #8 v2 のグループの Settings › Sync に除名，交代，復旧，旧 held edit の破棄，旧リセットのボタンが無いことを試験している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: t1vc に計画（syncffi-0.md）を頼んだ．範囲（v1 の経路の扱い，単位 8 で v2 にする設定の流れ）は design が決めてから実装する．

2026-12-22: 計画ができた（syncffi-0.md）．作成，追加，初回の統合，送受信を v2 に．design に旧経路（案 A / B），参加側の初期 head の渡し方，無効にする操作を確認中．

2026-12-22: design の決定（design-to-orch-ffi-76.md）．(1) 旧経路は案 A，製品のコードが旧 FFI に届かないことを check-conventions.py の規則で示す．(2) 参加側の起点はスポンサーの検証済みの今の pin（epoch，revision，manifest のハッシュ）．revision 1 から証明をたどると，回収が始まった 30 日以上前のグループで必ず止まるため．(3) 後の単位の操作は v2 のグループで隠し，単位 12 まで Preview を出さない．t1vc は計測の道具の仕上げの後に 8A から実装する．

2026-12-22: t1vc が 8A の実装を始めた．

2026-12-22: 8A ができた（syncffi-1.md）．Rust 1,195 件，Swift 1,389 件，規約が成功．NewBase の後の名簿の更新は 8C，旧 API の検査は Swift の移行の段，periodic_sync は単位 9 の統合後．t1vd の審査待ち（単位 9 の後）．t1vc は 8B に進む．

2026-12-22: 8B ができた（syncffi-2.md）．Rust 181 件，workerd の 400 タブの中断・再開，Swift 1,390 件，規約が成功．8A は変えていない．審査は 8A と合わせて t1vd が行う．t1vc は 8C に進む（中継の変更が要るなら先に知らせる）．

2026-12-22: 8C ができた（syncffi-3.md）．中継の変更なし．workerd 3 件（回収後 31 日の参加，別の端末の確定による親の競合と再提出，8B の再試験），Rust 182 件，Swift 1,390 件，規約が成功．審査は 8A・8B の後．t1vc は 8D に進む．単位 9 の periodic_sync は 8A〜8D の commit の後に develop を merge してつなぐ（8E）．

2026-12-22: 8D ができた（syncffi-4.md）．旧 API の検査の規則，v2 のグループで除名・交代・復旧などを隠す，SyncSettingsCheck の移行，保留件数．規約，Rust 182 件，Swift 全試験，npm test，18762 の syncsettings と syncinvitation が成功．ARARAT_SYNC_TEST_PORT 未指定なら 8787．実画面，実 Keychain，VM は未確認．8E（develop の merge と periodic_sync）は 8A〜8D の commit の後．

2026-12-22: 8A・8B の審査で合格（syncffi-review-1.md），must-fix なし．should-fix 9 件（端末に残す項目の保護の試験，承認後の編集の拒否と初回の送信分割の既定の試験，旧 API の規約の禁止名，一時失敗の再試行が 15 秒固定，保留数が同期の終わりまで待つ，Wait の中継時刻の試験，restore_replica_group の名簿 1 件前提（8C），隠すボタンの試験（8D），初回の送信キューが image に全件入り WAL が残量に比例する見込み）．8C・8D の審査の後にまとめて t1vc が直す．

2026-12-22: t1vc が 8A・8B の should-fix を直している（syncffi-5）．

2026-12-22: 8A・8B の should-fix 9 件の直しができた（syncffi-5.md）．6 変異すべて検出，Rust 1,199 件，Swift 1,385 件，npm test，規約が成功．製品の変更は一時失敗の再試行だけ（保留数は 8D で既に Mutex を待たない形）．4,000 タブの初回の送信で 1 確定（128 件）の WAL の中央値 4,521,732 B，残量に比例しない．8D と合わせて審査に出す．

2026-12-22: 8C の審査で合格（syncffi-review-2.md），must-fix なし．参加側はペアリングで受けた pin のハッシュを起点に検証し，中継の申告だけで導入する経路は無い．審査 1 の should-fix 7 は直っている．should-fix 5 件（名簿の追従の試験，floor より下の pin の停止，参加 revision の否定側，中継の floor の申告，Swift のペアリング）を t1vc が直す（syncffi-6）．t1vd は 8D と syncffi-5 を審査中．

2026-12-22: syncffi-6 で，中継が申告する回収の境界を pin と同じにすると，削除の記録を落としたままプレビューが通ることを t1vc が確かめた（審査 2 の should-fix 4 が実際の穴だった）．t1vc が直している．

2026-12-22: 8C の should-fix 5 件の直しができた（syncffi-6.md）．j02・j07・j08 を検出．回収の境界で削除の記録が抜ける問題はスポンサーの削除のダイジェストを照合して直した．旧形式の未完了の招待は引き継がない．実際の回収で削除の証拠が欠ける場合も停止．Rust 1,199 件，Swift 1,385 件，syncsettings，syncinvitation，npm test，規約が成功．審査 4 を t1vd の 8D の審査の次に置く．

2026-12-22: 8D と審査 1 の直しの審査で差し戻し（syncffi-review-3.md）．must-fix: Clear Archive の確定が replica_db の Mutex を取り，同期の HTTP 中は Ararat.workspace キューと後続の編集が止まる（基点に無い待ち）．審査 1 の should-fix 9 件は直った．旧 API の規則は漏れなし，隠す操作は定義ごと削除，port の既定 8787，保留件数の重複なし．WAL は 1 確定約 400 操作 × 約 11 KB で sync_rows のハッシュキーの散らばりが主因．should-fix: 参照されない画面の定義が残る，旧グループの資格情報が残った Mac で v2 の作成と参加ができない（未確定）．t1vc が直す（syncffi-7）．t1vd は syncffi-6 を審査中．

2026-12-22: syncffi-7 ができた．Clear Archive を保存用の接続で確定，参照されない画面を削除．Rust 1,200，Swift 1,375 ＋ 8，npm test，規約が成功．v1 のグループ（-v11 のアカウント）を持つ Mac は単位 8 の後に v2 の作成も参加も拒否されることを再現した（基点でも -v11 は legacy_sync_cleanup の対象外）．design に扱いを確認中（orch-to-design-unit8-88.md）．審査 5 は審査 4 の後．

2026-12-22: design の決定（design-to-orch-unit8-88.md）: SCHEMA_VERSION を 12 に上げ，現在のアカウントを base + -v12 にし，12 未満からの更新で base，-v9，-v11 を後片付けする．通知は単位 6 のカードと文言のまま．v1 の held edit は捨てる．schema 11 は main にもリリースにも入っていないので，リリース版の利用者には影響しない．t1vc が直す（syncffi-8）．審査 5 で syncffi-7 と合わせて見る．

2026-12-22: syncffi-8 ができた．SCHEMA_VERSION 12 と -v12，12 未満からの更新で旧 3 アカウントを消す，通知，作成と参加の再開，中断した削除の再試行を確かめた．Rust 1,200，Swift 1,375 ＋ 8，npm test，規約が成功．実機の Keychain と VM は使っていない．t1vd の審査 5（syncffi-7 と合わせて）待ち．

2026-12-22: 審査 4 の途中で t1vd が再現: syncffi-6 で足した削除のダイジェストの照合により，中継が削除を回収したグループへの参加が Invalid pinned deletion evidence で必ず止まる．結論は syncffi-review-4.md を待つ．

2026-12-22: 審査 4 で差し戻し（syncffi-review-4.md）．must-fix: 削除が 1 件でも回収されると，新しい Mac が Invalid pinned deletion evidence で参加できない．should-fix: 承認後・導入前に止まった参加をやり直す操作が無い，停止理由の文言．審査 2 の should-fix 1〜3・5 は直った．回収位置の出どころとやり直しの操作を design に確認中（orch-to-design-unit8-93.md）．

2026-12-22: design の決定（design-to-orch-unit8-94.md）: スポンサーが回収位置 F と F より後の削除のダイジェストを渡し，参加側は F で照合と絞り込みをする．加入の直前にスポンサーが回収の進みを確かめる．独立 pin が無い間は Cancel Pairing でやり直せる．文言 2 つ．t1vc が直す（syncffi-9）．審査 5 で syncffi-7〜9 をまとめて見る．

2026-12-22: 決定 94 の検査に単位 9 のコードが要るため，syncffi-8 までの変更を develop 86094fea に載せ直した（競合 3 か所．refs/orch/syncffi-8-develop）．Rust 1,215/0/54，規約が成功．Swift と npm test は syncffi-9 で流す．

2026-12-22: 再招待 → 導入の検査が送信元別の上限（毎分 120）の 429 で止まった．同じ分に 121 件，うち /v1/time 64 件．直しは単位 8 の統合後の別の task にする（design-to-orch-time-98.md）．自動取得中の 429 が 60 秒後に自動で続くかは単位 8 で確認し，続かなければ直す．114 件が 2 台の合計かは t1vc に確認中．

2026-12-22: 自動プレビューが 429 になると，その後の再試行が行われない不具合を t1vc が再現した（70 秒後もプレビューが届かない）．単位 8 で直し，試験を足している．114 件は 2 台の合計の推計．

2026-12-22: t1vc の syncffi-9 ができた（決定 94 の回収後の参加，独立 pin 前のキャンセル，自動プレビューの 429 の後の再試行）．Rust 1,215/0/56，Swift 1,386，npm test，syncsettings，syncinvitation が成功．429 の後 62.95 秒で再送して導入まで進む．t1vd が審査 5 を開始（写し）．t1vc は 8E（定期確認を periodic_sync につなぐ．syncffi-implementation-8.md）を開始．残る制限: 最後の照会と加入の確定の間に回収が進むと，加入後にキャンセルした端末が名簿に残り，除名まで回収が止まる（単位 12）．

2026-12-22: 定期確認から ACK を送る経路ができた（syncffi-10.md）．Rust 1,215，Swift 1,388，npm test が成功（t1vc の記録）．次は基点を develop 5bfcc1fb に移す（競合 5 ファイル，t1vc）．審査 5 は写しで継続中，8E は審査 6 で見る．

2026-12-22: 基点を develop 5bfcc1fb に移した（syncffi-11.md．snapshot は refs/orch/syncffi-11）．Rust 1,234，Swift 1,388，npm test，syncsettings，syncinvitation が成功（t1vc の記録）．審査 5 の結果の後，t1vd に審査 6（8E と基点の移動）を渡す．

2026-12-22: ステージングの計測（reports/measure-staging-1/．2 台 × 毎時 120 回，1 時間，等速，開始をずらした条件）．確定 240，相手の取得 240，確認と ACK 24．書き込みは rowsWritten 2,486（証明の削除 240 行を含む）+ setAlarm 101 = 2,587 行で，1 確定あたり 10.8 行．証明長は平均 1,419.6，最大 1,451 バイト．確定の 409 の再送は 5 回（どれも回収位置が進んだためで，すべて成功）．slot の 409 と再試行は 0．端末ごとの最大の待ち時間は 589 ms と 1,131 ms．CPU は合計 3,354 ms（780 要求，単純平均 4.3 ms，アラームを含む）．同じ負荷が 8 時間続くと約 20,700 行で，日次 100,000 行の約 21%（単純な 8 倍）．AC #5 の限界: 再試行時間と公平性は，競合が無く未測定．合成データで 1 グループ．Cloudflare の請求側の集計とは未照合．CPU の要求ごとの最大は未集計．開始をそろえた短い計測は，単位 8 の統合の後に design が行う．

2026-12-22: 審査 5 は合格（syncffi-review-5.md），must-fix なし．試験の不足 3 件を足し，単位 10 が入った develop（e3a486db）に移す（syncffi-implementation-10.md，t1vc）．その後，t1vd の審査 6 で 8E と基点の移動を見る．

2026-12-22: 単位 10 が入った develop（e3a486db）への移動と，審査 5 の試験 3 件の追加ができた（syncffi-12.md．snapshot は refs/orch/syncffi-12）．Rust 1,264，Swift 1,389，npm test（HTTP 40）が成功（t1vc の記録）．t1vd が審査 6 を実行中．

2026-12-22: 審査 6 の途中で must-fix 1 件: 同期を始めた後に 500 タブ以上を取り込むと，1 つの commit が 1 MiB を超え，その Mac の同期が止まる（編集は手元に残る）．直しは worktree synclarge で t1vc が開始．単位 8 に含めるかは design に確認中（orch-to-design-largeimport-107.md）．

2026-12-22: 既知の問題: 大きな取り込みで同期が止まる件は，design の決定で単位 8 に含めず，次の単位 synclarge（TASK-122）で直す（design-to-orch-largeimport-108.md）．審査 6 にほかの must-fix が無ければ，このまま統合する．

2026-12-22: 審査 6 で must-fix は大きな取り込みの 1 件だけ（TASK-122 で直す）．feat/sync-ffi-http に push した（af1ecb74 試験，2cfe5e46 実装，d326911e 設計書）．統合と，ステージングでの競合の計測を design に依頼（orch-to-design-unit8-115.md）．

2026-12-22: develop に統合した（844fa26b）．統合後の macOS の全試験は design が流して成功（XCTest 8，Swift Testing 1,383）．残りは AC #4（2 台の VM．TASK-122 の後）と AC #5（ステージングでの競合の計測を design が実施中）．

2026-12-22: 競合の計測（design，ステージング，全台が同時に slot を要求，各 20 回，4 倍速，合成データ，1 グループ，各 1 回．証拠は reports/measure-staging-2/）．2 台: 確定 40／40，slot の 409 は 20，最初の 409 から取得まで p50 5,188 ms，p95 5,399 ms，1 確定あたり 10.5 行，CPU 合計 708 ms．3 台: 確定 60／60，409 は 40，p50 5,494 ms，p95 6,294 ms，11.4 行，CPU 1,344 ms．先に取れた回数は 2 台で 11，9，3 台で 9，8，3．負けた端末はどの回も 1 回の再試行で取れた．待ち時間の約 5 秒は slot の期限による．受信の間隔が 15 秒なので許容する．4 台以上は未計測．

2026-12-22: develop d4a4dae0 の VM の確認（syncfull-vm.md の 1，2，4）で，新しいグループの作成，参加，両方向の編集の受信，取り込みの後の内容の一致を確認した．
<!-- SECTION:NOTES:END -->
