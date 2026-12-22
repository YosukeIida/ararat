---
id: TASK-122
title: 同期を始めた後の大きな取り込みを分けて送る
status: Done
assignee: []
created_date: '2026-12-21T22:45:47Z'
updated_date: '2026-12-22T02:35:59Z'
labels: []
dependencies: []
priority: high
ordinal: 128000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期を始めた後に 500 タブ以上を取り込むと，1 つの commit が 1 MiB を超え，その Mac の同期が止まる（TASK-114 の審査 6，t1vd，2026-12-22）．編集は手元に残る．design の決定は design-to-orch-largeimport-108.md: 単位 8 は先に統合し，次の単位で直す．入るまで 2 台の VM の確認，Preview，Stable は始めない．順序は，単位 8 → この単位 → TASK-120 → 単位 13 の FFI → 単位 10 の FFI．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同期を始めた後の 200，500，700，5,000 タブの取り込みが，もう 1 台で一致する．commit の数と行数を記録している
- [x] #2 分け方を枠の要求の前に保存し，途中の終了，開き直し，応答の消失の後も，二重にも欠落にもならない
- [x] #3 途中まで受信したもう 1 台で，親の無い項目や中身の欠けた split が見えない
- [x] #4 1 MiB，2,048 件，1 日の枠に収まる範囲で詰めて送り，小さい編集の commit の数は増えない
- [x] #5 分けられない 1 組が上限を超えるとき，理由を保存して保留し，受信と無関係な編集の送信が続く．関係する編集は待ち，元に戻すと保留が消える
- [x] #6 参加，再設定の後に載せ直す編集，順序キーの振り直しも同じ経路で分かれるか確認している
- [x] #7 別のプロファイルへの移動で 1 組が 1 MiB を超えるタブ数を測り，design に報告している
- [x] #8 Arc の再取り込みの検査が，送信側と同じ関数で大きさ，件数，1 日の枠を求め，検査を通ったものは送れる（414 と 415 タブの付近，長い URL とタイトルを含む）
- [x] #9 上限を超えるフォルダの復元は，その Mac で使えるまま保留し，受信，ほかの送信，ACK が続く．タブを減らして収まったら，操作なしで送る
- [x] #10 不可分な組の上限と，届く 2 つの操作の扱いを設計書 §6 の日英に書いている
- [x] #11 大きすぎる編集の保留中だけ，条件を満たせば ACK が進む．載せ直しと ack_limit を同じ保存に入れ，保存の前後で終了しても，墓標の回収の後に削除済みの項目が戻らず，2 台で一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 測定: Space ごとプロファイルを変えると 414 タブで 1,047,652 バイト，415 タブで上限を超える（t1vc）．画面からは作れない編集である．残る経路は，Arc でフォルダを移した後の再取り込みと，削除したプロファイルのフォルダの復元．扱いは design に確認中（orch-to-design-movelimit-111.md）．

2026-12-22: design の決定（design-to-orch-movelimit-112.md）: 形式と 1 MiB の上限は変えない．

2026-12-22: 大きすぎる編集を保留すると，送信待ちが空にならず ACK が進まない．削除済みの項目を戻す復元が無く，載せ直しが済み，未解決の送信が無いときだけ ACK を進める形で直す（orch-to-design-heldack-113.md）．

2026-12-22: ACK の条件を design が了承し，条件と試験を足した（design-to-orch-heldack-114.md）．§4 の日英にも書く．

2026-12-22: 実装 1 が終わり（synclarge-1.md），単位 8 の入った develop に移した（refs/orch/synclarge-1b）．実測: 200／500／700／2,000／5,000 タブの取り込みが 1／2／2／5／12 commit で届き，もう 1 台と一致．通常枠の行数は計算で 621／1,527／2,127／6,045／15,087．t1vd が審査 1 を開始．

2026-12-22: t1vd の審査と並行して，t1vc が単位 10 の直しの入った develop に合わせている（worktree syncsplit，syncsplit-implementation-1.md）．未送信の件数は，操作 ID とインデックスの集合の組で数える形に揃える．

2026-12-22: 単位 10 の直しの入った develop に合わせ，件数を操作 ID ごとに数える形に揃えた（syncsplit-1.md，refs/orch/syncsplit-1）．

2026-12-22: 審査 1 は差し戻し（synclarge-review-1.md）．500，700，3,000 タブの取り込みは 2 台で一致．must-fix: (1) 保留中のフォルダに子フォルダを作ってタブを入れると送信が全部止まる (2) 検査を通った取り込みが保留になる 2 つの場合．順序キーの振り直しは design に確認中（orch-to-design-reorder-125.md）．直しは syncsplit-implementation-2.md（t1vc）．

2026-12-22: 順序キーの振り直しは，上限に収まらないときだけ並びの順に連続した範囲で分けて送る（design-to-orch-reorder-126.md）．直しは t1vf（syncsplit-implementation-2-1.md）．

2026-12-22: 審査 1 の直しができた（syncsplit-2.md，refs/orch/syncsplit-2）．追加の試験 11 件は，直す前に 9 件失敗，直した後は全件成功．t1vd の審査 2 へ（syncsplit-review-2.md）．

2026-12-22: develop に合わせた差分（競合の解消と件数の形）は受理（syncsplit-review-1.md）．審査 2 は進行中で，must-fix を 2 件再現: 保留中に削除して Arc を取り込み直すと panic し開き直しても続く．同じ順序キーのあるフォルダで離れた 2 タブを split にして取り込み直すと同期が無限ループになる．

2026-12-22: 審査 2 の先行 2 件の直しを t1vf が開始（syncsplit-implementation-2-3.md）．未送信の削除の後の取り込み直しは 1 つの変更に統合し，つながりと並びが循環するときはつながりを優先する（orch-to-design-cycle-134.md）．

2026-12-22: 保留になったフォルダは，タブを外へ移しても保留が解けなかった．出ていくタブを先に確定させ，フォルダを後から送る形に直す（design-to-orch-shrink-138.md）．Archive に入れる場合は直さず，§6 に書く．

2026-12-22: 直し 3 ができた（syncsplit-3.md，refs/orch/syncsplit-3）．審査 2 の 2 件を直し，タブをフォルダの外へ移すと保留が解ける．t1vf の試験は Rust 1,284 件，npm（HTTP 66 件）が成功．審査 3 待ち（syncsplit-review-3.md）．

2026-12-22: 審査 2 は差し戻し（syncsplit-review-2.md）．must-fix 2 件は syncsplit-3 で直したとの報告．無限ループは普通の操作でも起きる．検査が届けられる取り込みを拒否する件は審査 3 で確認する．審査 3 を t1vd が開始．

2026-12-22: 審査 3 で受理（syncsplit-review-3.md．must-fix 無し）．fix/sync-split-edits 9a0ba64d を push．develop への統合待ち．私の試験は Rust 1,284 件，npm（Vitest 134 件，HTTP 65 件）が成功．should-fix の試験と，検査が届けられる取り込みを拒否する件は syncnotice で扱う．保存する送信待ちの形が変わり，移行は無い．

2026-12-22: develop に統合（99387777）．
<!-- SECTION:NOTES:END -->
