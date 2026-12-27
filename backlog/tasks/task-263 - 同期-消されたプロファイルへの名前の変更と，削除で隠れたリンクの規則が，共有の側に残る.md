---
id: TASK-263
title: 同期-消されたプロファイルへの名前の変更と，削除で隠れたリンクの規則が，共有の側に残る
status: Done
assignee: []
created_date: '2026-12-26T17:28:47Z'
updated_date: '2026-12-27T16:38:56Z'
labels: []
dependencies: []
priority: low
ordinal: 269000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-256 のレビュー（reports/deleted-elsewhere-review-final.txt の「task にする物」）で見つかった．前からある．(1) プロファイルの名前の変更が送信待ちの時に，そのプロファイルの削除が届くと，消されたプロファイルの名前が共有の側へ送られる．画面には出ない．(2) 削除で隠れたリンクの規則は「Route removed」の知らせが出ず，共有の側にも残る．その Mac で Delete Data… か Keep as New Profile を選ぶと消える
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 消されたプロファイルの名前の変更が送られない
- [x] #2 削除で隠れた規則が，共有の側から消えるか，残す理由が仕様にある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．合わせた形でコア 1,297，ffi 204，中継 1,108，Swift 1,617 件が合格

2026-12-27: 残りは #2（返事を待つ間，隠れた規則が共有側に残る理由と期間を規約に書く）．根拠: reports/board-triage-final.txt

2026-12-27: #2 は，規則が残る理由を docs/sync-protocol（英日）に書いた（pstack/sync-leftovers/work，4726d1c7）．動作は変えていない

2026-12-27: レビュー合格．0.0.12 の束に入れた．残り: 束の全試験

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
