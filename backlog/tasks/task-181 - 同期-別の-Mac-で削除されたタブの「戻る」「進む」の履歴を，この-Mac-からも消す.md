---
id: TASK-181
title: '同期: 別の Mac で削除されたタブの「戻る」「進む」の履歴を，この Mac からも消す'
status: Done
assignee: []
created_date: '2026-12-24T04:04:32Z'
updated_date: '2026-12-31T05:35:09Z'
labels:
  - unit:remote-history-purge
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/remote-history-purge.md
priority: medium
ordinal: 187000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
別の Mac でタブを完全に削除しても，この Mac に，そのタブの「戻る」「進む」の履歴ファイルが残る．docs/sync-protocol.md の 251 行は削除すると定めているが，v2 に処理が無い（旧方式にはあった．t1vd の照合，envelope 549 の 4）．データは失われないが，消したはずの閲覧の履歴が残る．Preview の後に直す（決定 550）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 別の Mac の削除を受け取ると，そのタブの履歴ファイルが消える
- [x] #2 削除の途中でアプリが終了しても，次の起動の後に消える
- [x] #3 Archive に入れただけのタブ，移したタブ，復元したタブの履歴は，今の規則のまま
- [x] #4 修正前の版が残した，持ち主のタブが無い履歴ファイルの扱いを決めている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．削除を変えるので，後で別の子がレビューする

2026-12-25: 実装が完了（d0e1b6ab）．完全な削除を受信した時に，履歴を消す予定を同じトランザクションで残す．旧版で残ったファイルは，見分けられないので消さない．子（Claude）がレビューと Swift の試験をしている．中継の試験は乱数の後

2026-12-25: Claude Opus のレビューで，統合を止める指摘は無し（reports/review-181.txt）．消しすぎは見つからない．Swift 4 件が合格．残りは中継の試験（乱数の後）と，VM で実際にファイルが消えること．残る履歴 2 つは TASK-212

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．#3 は満たさない: 旧版が残したファイルは，正しい削除か復旧で欠けただけかを見分けられず，起動時に消さない（sync-protocol.md:269）．消せる方法があるかは TASK-212 の #1 と一緒に決める

2026-12-27: 残りは #3 だけで，TASK-212 と一緒に扱う．根拠: reports/board-triage-final.txt

2026-12-31: 残りは #3 だけ．修正前の版が残した，持ち主のタブが無い履歴ファイルの扱い．案A（勧め）: 今のまま．90 日で整理され，閲覧データの消去でも消える（engine/ararat/ararat_history_files.cc の Clear がフォルダごと空にする）．使っていないプロファイルの分は 90 日を過ぎても，次に使うまで残る．案B: 起動時に持ち主の無いファイルを全部消す．復旧で一時的に欠けたタブの履歴まで失う恐れがある．案C: 設定に消すボタンを足す．owner の判断待ち（design に送った）

2026-12-31（owner の決定，t27t の画面で確認）: 案A．修正前の版が残したファイルは一律には消さず残す．90 日の整理と閲覧データの消去に任せる．元の #3「既に残っている，持ち主のタブが無い履歴ファイルも消える」は取り下げ，扱いを決めた事を条件に替えた
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
別の Mac で完全に削除したタブの履歴ファイルは，この Mac からも消える（0.0.12 までに公開済み）．修正前の版が残した分は 90 日の整理と閲覧データの消去に任せる
<!-- SECTION:FINAL_SUMMARY:END -->
