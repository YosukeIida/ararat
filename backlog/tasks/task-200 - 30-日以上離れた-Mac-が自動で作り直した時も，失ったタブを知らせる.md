---
id: TASK-200
title: 30 日以上離れた Mac が自動で作り直した時も，失ったタブを知らせる
status: Done
assignee: []
created_date: '2026-12-24T23:48:37Z'
updated_date: '2026-12-25T10:20:27Z'
labels:
  - unit:lost-tab-notices-3
dependencies:
  - TASK-131
  - TASK-201
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/lost-tab-notices-3.md
priority: high
ordinal: 206000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
30 日以上使わなかった Mac は，自動でほかの Mac に合わせる．移した後に送れていなかったタブが消えても，「Unsent edits on this Mac were discarded.」としか出ず，題名も URL も分からない（reset.rs:1054，WorkspaceSync.swift:315）．

owner に聞いていること: A. 今のままか，B. 失ったタブの題名と URL も出し，開き直せるようにする（推奨）か
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 決めたとおりに出る．利用者が確認して捨てた時の表示は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25 owner の決定: B．失ったタブの題名と URL を，今ある知らせと同じ形で Settings の Sync に出し，開き直せるようにする．TASK-159 の残りと同じコードなので，1 つの子に一緒に渡す．TASK-131（知らせ）と TASK-201（作り直し）が同じファイルを変えているので，その後に始める

2026-12-25: 200 と 159 の残りを 1 つの子（Codex）に渡した．土台は 131 と 201 を合わせた版

2026-12-25: 実装が完了（451305b2）．500 件を失った時の保存は約 11 ms．子（Claude）がレビューと Swift の試験をしている．中継の試験は乱数の後

2026-12-25: Claude Opus のレビューで，統合を止める指摘は無し（reports/review-200.txt）．Swift 176 件が合格．
- 残り: 自動の作り直しで，復元しただけのタブと新しいタブが知らせなしで消える．決めた目的（失ったタブを開き直せる）に入るので，一緒に直す（envelopes/pstack/lost-tab-notices-2.md．枠が空いたら始める）．
- 限界: 新しい理由の知らせが残ったまま v0.0.11-preview.1 に戻すと，同期できない．リリースノートに書く

2026-12-25: 仕上げを子（Codex）に渡した

2026-12-25: 仕上げが完了（lost-tab-notices-2）．復元しただけのタブと新しいタブも知らせ，残ったタブの知らせは外す．途中で終了した時の再開の処理が変わったので，子（Claude）がもう一度レビュー中

2026-12-25: 再レビュー（reports/review-200b.txt）で，途中で終わった作り直しの後に編集したタブが，次の同期で知らせなしに消えると分かった．残ったタブの知らせを外す処理を，丸ごと削って直す．まれに余分な知らせが出るのは受け入れる．子（Codex）に渡した

2026-12-25: 直した（lost-tab-notices-3，bc9ea3e4）．知らせを外す処理を削り，途中で終わった後の処理を元の形に戻した．core 180 件が合格．画面のコードは，Swift 176 件が合格した版から変わっていない．親が差分を読み，問題なし．残りは中継の試験

2026-12-25: まとめた版の中継の試験で lost_reimport_before_profile_deletion が初めて流れ，失敗した．元の仕事だけの版でも同じ．製品ではなく試験の前提の誤り: 表示中の Space のプロファイルの行だけが Archive に出るのに，そのプロファイルの Space が無い窓から Clear していた．直して合格（59b8dd13）

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
