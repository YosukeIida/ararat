---
id: TASK-195
title: 次の Preview の前の画面の確認を 1 回の VM で済ませる
status: Done
assignee: []
created_date: '2026-12-24T19:38:20Z'
updated_date: '2026-12-31T09:18:28Z'
labels:
  - unit:preview-screens
dependencies:
  - TASK-190
  - TASK-191
  - TASK-194
  - TASK-338
priority: low
ordinal: 201000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 画面の確認だけが残った項目が，104，118，152，156，161，170 に分かれている
なぜ: VM は 1 台ずつなので，task ごとに見ると何度も起動し直す
終わり: 下の画面を，次の Preview に入れる版の VM で全部見て，結果を元の task に書いている
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 161: Peek のアドレスの tooltip と VoiceOver，⌘O とホバーと押下の表示，検索欄の件数の VoiceOver の通知
- [x] #2 170: アドレスを VoiceOver がボタンとして読み，押して入力欄を開ける
- [x] #3 152: 右クリックからの翻訳の実行と Show Original
- [x] #4 156 と 118: 再試行の時刻の表示と，118 の #15 の画面
- [x] #5 コントラストを上げる設定，長い名前，暗い外観，幅の狭い分割
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: #1，#2，#5 は同期の組を待たずに，097・173・197 の VM の確認で一緒に見る．#4 は同期の組の版で見る

2026-12-25: #1（件数の通知を除く），#2，#5 を見た．見つけた問題は TASK-207〜210．残りは #3（VM が外につながらず翻訳を実行できない）と #4（同期の版で見る）

2026-12-25: #4 の 156 は確認した．118 の #15 は TASK-118 で済み

2026-12-25 訂正: #4 のうち 156 は確認したが，118 の #15 の画面（フレーズの変更の確定の後に終了し，起動し直すと，そのことが伝わり，新しいフレーズを表示できる）はまだ見ていない．印を外した．Preview の前の全 VM の確認で見る

2026-12-25: #4 の 118 の #15 を VM（macOS 27，caf4416e）で見て合格．フレーズの変更の確定の直後に強制終了 → 起動し直すと Settings › Sync に「Save your new recovery phrase. Your previous phrase no longer works.」が出て，24 語を表示でき，Done の後は再起動しても出ない．起動しただけの窓には案内は出ない．画像は data/gate027-hand

2026-12-25: 全 VM（26.4 は合格．27 は 3 項目を新しい VM で流し直して 2 回とも合格）の後，0.0.11-preview.2 を公開した

2026-12-27 保留: 残りは #3（翻訳の実行．VM が外につながらない）と #1 の件数の通知だけ．急がないので Low にした．#3 は実機で見る

2026-12-31: 根拠の記録 ~/.local/share/ararat-dev/data/gate027-hand は，この task が終わったら消す．

2026-12-31: screens-195（Claude Opus，medium）に出した．件数の VoiceOver と，手元の偽のサーバーでの翻訳の実行

2026-12-31: 公開版 0.0.22 を VM（macOS 27.2.1）で確認（data/screens-195/）．#3 は合格．翻訳は Apple の端末内の仕組みで，VM に言語データが無いので模擬の翻訳器で見た．言語データの入った Mac での本物の翻訳結果は未確認．#1 の件数は VoiceOver が読まず不合格（TASK-338）．直った後に VM でもう一度見て閉じる

2026-12-31: #1 の件数は，TASK-338 の直しの後に VM の VoiceOver で読まれる事を確認（27.2.1 と 26.4）
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
残っていた画面の確認が済んだ．VoiceOver の不具合 2 つを見つけて直した（338，339）．Apple の本物の翻訳結果は，言語データのある Mac では未確認
<!-- SECTION:FINAL_SUMMARY:END -->
