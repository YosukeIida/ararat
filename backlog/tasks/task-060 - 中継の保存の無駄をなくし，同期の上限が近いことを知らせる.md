---
id: TASK-060
title: 中継の保存の無駄をなくし，同期の上限が近いことを知らせる
status: Done
assignee: []
created_date: '2026-12-17T00:04:17Z'
updated_date: '2026-12-17T21:47:31Z'
labels: []
dependencies: []
ordinal: 66000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
グループ全体のログには，減らない上限（100,000 本，224 MiB）がある．checkpoint でも鍵の交代でも減らない．1 日 8 時間の利用で，1 台が 1 時間に 120 本を送ると約 104 日，2 台では約 52 日で達する（synccheckpoint-1.md の計算）．達すると，所有者は新しいグループと復旧フレーズを作り直すことになる．design が Stable の条件に決めた（synccheckpoint-design-1.md）．分析は，TASK-053 で形式を凍結する前に終える．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 中継の保存量と 1 日の枠に収まることを，実際の制限の値で示す
- [x] #2 上限の 75% と 90% で，実際の量を示して知らせる
- [x] #3 中継の表の形が変わり，短いログ 1 本の保存量が今の半分以下になる（実際の DO の databaseSize で示す）
- [x] #4 最大の鍵の交代に必要な容量を，普通の追記が使い切らない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が分析を始めた（synclifetime，固定する予定の形 2724604f の上）．

分析が終わった（synclifetime-1.md）．固定する記録への追加は要らない．目標の使い方では今の 10 万本に約 52 日で届く．全部の中身を残して上限を上げる案 a を推奨（有料の契約が要る）．範囲と費用を design に確認中．中継の表の形を変えると 1 本の保存量が約 3 分の 1 になる見込みで，t1t2 が計測している．

design の決定（synclifetime-design-1.md）: 2 つに分ける．上限の引き上げと大きい履歴の検証は TASK-077（Stable の後，公開から 30 日以内）．このタスクは Stable の条件のまま．本番への反映は，審査と VM の後に design がオーナーの承認を得て行う．

前半の実装が終わった（synclifetime-2.md，snapshot 82263d06）．短いログ 1 本が 5,202 から 1,925 バイトになった．審査は TASK-070〜073 の次．

design の決定（synclifetime-design-2.md）: 8 台で枠を超えることは受け入れる．無料の契約で毎日使える台数の目安を仕様に書く（1 台 8 時間で 5 台まで，§8 の式による計算）．

無料の契約の台数の目安（1 日 8 時間で 5 台）を §8 に日英で書いた（snapshot 46718d14，審査はこれを見る）．私の側の core と FFI は 956 件成功，Swift は実行中．

私の側の全試験が成功した（82263d06）: core と FFI 956 件，Swift 1,331 件と XCTest 8 件，失敗 0．46718d14 との差は docs の 1 文だけである．審査を待つ．

審査（synclifetime-review-1.md）で必須 3 件: 1) 748 MB を超える鍵の交代の後，ack と追記が 507 のまま戻らない．2) 今の本番の版は署名のない要求で古い形の表を作るので，反映の直前と直後に DO が 0 個かを確かめる（または作り直すコード．design が決める）．3) 容量で止まった後も almost full と出る．1 と 3 は t1t2 が直す（synclifetime-implementation-4.md）．

design の決定（synclifetime-design-3.md）: 本番の表は手順で守る（反映の直前，直後，10 分後に DO の数を確かめ，3 回とも 0 なら終わり）．1 個以上あれば止め，まず新しい世代か新しい class を検討する．中継は審査の後，アプリより先に反映する（オーナーの承認の後）．

2 回目の直しができた（synclifetime-2.md の Round 2，snapshot b89d532b）．大きい鍵の交代の後も ack と追記が再開する（最大の場合は 449 回の回収，5 秒ごとで約 37 分）．止まった後は，止まったことと手元に残ることを表示する．v0.0.7，preview.22，76d31339 の同期のコードが新しい中継で動いた．席の試験: 中継 27，HTTP 10，Rust 956，Swift 1,331 と 8（Keychain を尋ねる 1 件は除外）．2 回目の審査中．

2 回目の審査: 中継は先に反映してよい．アプリも承認（synclifetime-review-1.md の Round 2）．残った 1 件（大きい鍵の交代の直後に招待と最初の公開が 507）は，審査が確かめた直しと試験 2 件を入れた．中継は fix/relay-room の 61e57b18 を push した（中継の試験 29 件成功）．design がオーナーに本番への反映の承認を求める．アプリは finalstack に合わせる．

中継 61e57b18 の最後の直しも承認（relayroom-review-1.md）．design が develop へ統合し，オーナーの承認の後に本番へ反映する．

中継は develop に入った（19fee797）．作業用の worktree と branch は消した．本番への反映はオーナーの承認待ち．アプリは finalstack で統合する．

アプリと文書を積み重ねに入れた（24 番目まで，a47448a6）．統合版と 61e57b18 の中継で HTTP 13 件が成功．

積み重ねに移したアプリと文書の審査は可，必須なし（finalstack-review-1.md の 6）．

積み重ね a47448a6（26 commit）で私の側の全試験が成功: core と FFI 998 件，Swift 1,339 件と XCTest 8 件，失敗 0．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM（2026-12-18）: 版 7 と 8 のデータからの更新は合格．続けて新しいグループの確認中．

design がオーナーの承認を受け，本番の中継を反映した（2026-12-18 04:52，版 eb3aabf4，戻す先は 493f278e）．DO は直前も直後も 0 個，/v1/time は 200 で世代も一致．

design が develop に統合した（8df44d0d，2026-12-18）．中継は本番に反映済み．本文 1,303 B のログ 1 本の保存量は 5,202 B から 1,925 B（ローカルの workerd の DO，synclifetime-2.md）．75% と 90% の知らせは自動の試験だけで確かめ，VM の画面では見ていない．
<!-- SECTION:NOTES:END -->
