---
id: TASK-206
title: 'Clear Archive: 期限だけで Archive と判定される分割と，複数の分割がまたぐ場合の試験'
status: Done
assignee: []
created_date: '2026-12-25T00:01:14Z'
updated_date: '2026-12-25T01:13:00Z'
labels:
  - unit:clear-expired-split
dependencies:
  - TASK-198
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/clear-expired-split.md
priority: low
ordinal: 212000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
共有の状態ではまだアーカイブされていない，期限切れの分割を 65 件以上の Clear に含めると，ペインが対象から外れて残る．core の API を直接呼ぶ再現だけで起き，アプリの操作では届かない見込み．docs は，期限だけで表示した行も Clear の対象と書いている．

直しの案（未検証）: send.rs:759 の除外から，ほかの Clear の項目を外す．根拠と再現は reports/review-198.txt，review-198-probe.rs．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 上の並びで，分割とペインが 3 つとも消える
- [ ] #2 複数の分割や兄弟のペインが 64 件の境界をまたぐ試験が，アプリの経路（capture_clear）を通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（OpenCode Go の DeepSeek V4.1 Flash 1214 max）に渡した．土台は TASK-198 の版．削除に関わるので，後で別の子がレビューする

2026-12-25: 実装が完了（a6eebba9．製品は 1 行）．関係する試験は全部合格と報告．子（Claude）がレビュー中
- DeepSeek の実績（2 件目）: 直しは今のところ 0 回．約 18 分

2026-12-25: **統合せずに閉じる．** レビュー（reports/review-206.txt）で，期限だけで Archive と判定される行は，アプリの一覧にも Clear の対象にも入らないと分かった（capture_clear は手元で Archive にある行だけを選ぶ）．120 件で再現しても送信待ちは 0 件で，利用者には起きない．直し（a6eebba9）は正しいが，届かない場面のための処理なので入れない．仕様書の文と，境界をまたぐ試験は TASK-198 で直す
- DeepSeek の実績（2 件目）: 直しは 0 回．約 18 分．実装は指示どおり．前提の誤りは，指示を書いた親の見落とし
<!-- SECTION:NOTES:END -->
