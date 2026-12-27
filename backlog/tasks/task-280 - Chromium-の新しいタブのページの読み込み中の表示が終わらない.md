---
id: TASK-280
title: Chromium の新しいタブのページの読み込み中の表示が終わらない
status: In Progress
assignee: []
created_date: '2026-12-27T11:27:42Z'
updated_date: '2026-12-27T12:22:11Z'
labels: []
dependencies: []
priority: low
ordinal: 286000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
chrome://new-tab-page/ で，ページは出るが読み込みが終わらない．ungoogled の block-requests.patch の if ((true)) return; が，Google bar の取得を返事なしで終えるため．直し方の案: callback に TRANSIENT_ERROR と空の値を渡してから戻る（エンジンの build が要る）．data/gate039-peek/result.md．TASK-279 と一緒に直せる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 ページを開いて数秒で読み込み中の表示が終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（close-twice-ntp）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/close-twice-ntp/work，5e56c8cf）．親が差分を読んだ．0.0.13 向け．残り: Swift，エンジンの build，VM
<!-- SECTION:NOTES:END -->
