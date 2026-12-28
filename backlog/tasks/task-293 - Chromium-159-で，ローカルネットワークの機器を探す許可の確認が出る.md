---
id: TASK-293
title: Chromium 159 で，ローカルネットワークの機器を探す許可の確認が出る
status: Done
assignee: []
created_date: '2026-12-27T20:30:00Z'
updated_date: '2026-12-28T00:34:13Z'
labels: []
dependencies: []
priority: high
ordinal: 299000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.13 の候補（159.0.8154.113）を macOS 27 の VM の全検査で流すと，macOS の「Allow Ararat to find devices on local networks?」が Ararat の前に出て，screen-commandbar，screen-little-window，screen-window-drag，profiledelete live が 2 回続けて落ちた（gate050，gate052）．単独で流すと合格する．0.0.12（158）では出ていない．利用者の画面にも突然出る恐れがある
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 何がローカルネットワークへ通信しているかが，記録で分かっている
- [x] #2 利用者が機器を探す操作をしない限り，確認が出ない（0.0.12 と同じ）
- [x] #3 macOS 27 の全検査が，確認に塞がれずに合格する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Claude（local-network-159）に出した．VM の使用も任せた．0.0.13 の公開を止める

2026-12-28: 原因: Chromium が起動ごとに作る主実行ファイルのハードリンク（code_sign_clone）を，macOS が Ararat の場所と取り違え，答え済みの許可を聞き直す．0.0.12 でも同じ手順で出た．リンクを作らないようにした（f2d73badf）．LAN 宛ての通信は DNS だけで，機器の探索は 0 件．直す前は 2/2 で失敗，直した後は 12 回の起動で 0 回．残り: 0.0.13 の全 VM（gate053）

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
