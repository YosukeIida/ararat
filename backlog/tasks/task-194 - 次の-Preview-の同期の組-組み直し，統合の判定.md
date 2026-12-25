---
id: TASK-194
title: '次の Preview の同期の組: 組み直し，統合の判定'
status: Done
assignee: []
created_date: '2026-12-24T19:38:19Z'
updated_date: '2026-12-25T00:57:51Z'
labels:
  - unit:sync-set
dependencies:
  - TASK-193
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/pstack-handover-orchestrator.md
priority: high
ordinal: 200000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 172，185，空の分割，193，104 の #3 は別々の ref にあり，合わせた 1 つの commit での試験がまだ無い
なぜ: 同じファイルを変えるので，別々に合格しても合わせると壊れることがある
終わり: 決めた順に組み直した commit が全部の判定に合格し，develop に入っている
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 172，185，空の分割（split-check-3 を含む），193，104 の #3 の順で，試験，実装，文書の commit に分かれている
- [x] #2 乱数 1096000〜1096499 の 500 種で失敗 0
- [x] #3 Rust，npm，Swift，20,000 タブの全試験で失敗 0
- [x] #4 期限の案内が，VM で Archive を開いた時に出る
- [x] #5 develop に統合されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: develop の上に決めた順で組み直した（pstack/sync-set/work，558ed240）．104 の差分は元と行数まで一致．
- core の tests/archive.rs の 2 件が，空の分割の変更から失敗していた．試験データに空の分割が残っていたためで，試験の commit で直した．
- 次: 1097353 を 5 回，1097480〜1097519，Rust と npm の全試験（judge.sh で順に流す）→ Swift，2 万タブ，1096000〜1096499 → VM

2026-12-25: 558ed240 の判定．1097353 を 5 回と 1097480〜1097519 の 40 種は失敗 0．Rust の全試験は合格 1439，失敗 2（auto_archive の local_times_replay_…，store の deleting_an_archive_entry_…）．子（Codex）が原因を調べている

2026-12-25: Rust の 2 件は，試験データに空の分割が残っていたため．空の分割の試験の commit に入れて組み直した（8e872fb8．製品は 558ed240 と同じ）．Rust 1441 件が合格．次: VM の確認が終わったら，検証の子が Rust，npm，Swift，2 万タブを流す

2026-12-25: 8e872fb8 で全試験が失敗 0．Rust 1441，npm 1099（中継 950），Swift 1521（skip 1），2 万タブ 1（log は data/logs/orch-8e872fb8）．
- Clear で残した物の理由: Local 2，SharedParentOnly 1．
- どの一覧からも流れない試験が 33 種類ある（計測用のほか，core の *_http など．TASK-186 で扱う）．
- 次: 1096000〜1096499 の 500 種

2026-12-25: 8e872fb8 の VM の自動の検査は 64 件が合格．syncsettings は，道具の期待値が古かっただけ（検査の profiles は 2 から 4 に増えている）で，アプリの結果は合格．乱数 1096000〜1096299 は失敗 0

2026-12-25: 乱数 500 種が不合格 0．develop に統合した（caf4416e）．製品のファイルは，試験した 8e872fb8 と同じ
<!-- SECTION:NOTES:END -->
