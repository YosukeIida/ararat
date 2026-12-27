---
id: TASK-212
title: '同期: 長く使わなかった Mac と時計が遅れた Mac で，削除したタブの閲覧履歴が残る'
status: Done
assignee: []
created_date: '2026-12-25T00:32:26Z'
updated_date: '2026-12-27T16:38:55Z'
labels: []
dependencies:
  - TASK-181
priority: low
ordinal: 218000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-181 の後も，次の 2 つでは，別の Mac で完全に削除したタブの「戻る」「進む」のファイルが，最長で 90 日の整理まで残る．

- 30 日以上使わなかった Mac の作り直し: 古い削除は印が残っていないので，行が欠けただけの場合と見分けられず，消さない．
- この Mac の時計が遅れている時: 履歴を消す基準の時刻がファイルの時刻より前になり，残すことがある．起きる幅は狭い．実際のファイルでは未確認．

根拠は reports/review-181.txt の「task に積む」．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 作り直しで無くなったタブの履歴を，消しすぎずに消せる方法があるかを決め，仕様書に書いている
- [x] #2 Archive に入った時刻も含めて，基準の時刻を決める
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 旧版が残した，持ち主のタブが無い履歴ファイル（TASK-181 の #3）も，#1 で一緒に決める

2026-12-26: 回収後の写しを置換した時も，別の Mac で消したタブの「戻る」「進む」の履歴を消す記録が作られない（reports/copy-replace-review-2-final.txt の (b)．試験は data/task133/review2-staged.rs）

2026-12-27: 181 の #3 を含める．案: 置き換えの前後の検証済みの状態から削除を証明できる時だけ，履歴も消す．一律には消さない．139 の統合の後に出す．根拠: reports/board-triage-final.txt

2026-12-27: Codex（history-purge）に出した．181 の #3 を含む

2026-12-27: 直しが届いた（pstack/history-purge/work，3f59621a．181 の #3 を含む）．親が差分を読み，sync-leftovers と合わせて（11242c19）レビュー中．残り: 中継と Swift の試験，VM の history-purge

2026-12-27: レビュー（reports/history-purge-review-final.txt）で止める指摘 1 件: グループに参加し直した Mac では，回収後に履歴が残る（前からある）．もう 1 件: 進んだ時計の時刻が以後のタブに移る（この直しで発生）．Codex（history-purge-rejoin）が直している．残すべき履歴を消す例は見つからなかった

2026-12-27: 参加し直しの消し残し（9cec02ca）と，未来の時刻の移り（b6185190）を直した．Rust 1,316 件合格．親が差分を読んだ．2 回目のレビュー中（history-purge-review-2）．残り: 中継，Swift，VM の history-purge

2026-12-27: 2 回目のレビューも合格（reports/history-purge-review-2-final.txt）．0.0.12 の束に入れた．残り: 束の全試験，VM の history-purge

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
