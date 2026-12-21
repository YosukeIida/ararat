---
id: TASK-103
title: '同期の作り直しの単位 2: 項目の暗号化，チケット，バッチ，manifest，削除の印，root の共通の試験ベクトルを作る'
status: Done
assignee: []
created_date: '2026-12-21T03:23:53Z'
updated_date: '2026-12-21T05:35:59Z'
labels: []
dependencies:
  - TASK-101
  - TASK-102
ordinal: 109000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 2．§1〜§4 の形式（項目の外部 ID と暗号化，確定枠のチケット，署名付きバッチ，manifest の連鎖，削除の印，状態の root と疎な二分 Merkle 木）を，Rust の core が作り検証する関数と，中継と Rust の両方が読む試験ベクトルにする．改変したフィールドを拒否する．単位 3（DO）と単位 5（Rust の検証）の土台．旧経路は単位 14 まで残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 §1〜§4 の各形式について，正準 CBOR のバイト列，ハッシュ，署名の試験ベクトルが fixtures に置かれ，作り方が README（日英）に書かれている
- [x] #2 Rust の試験がベクトルを作り直して一致し，各フィールドを 1 つずつ改変したものを拒否する
- [x] #3 中継（server）の試験が同じベクトルを読み，中継が検査する部分（チケット，バッチの署名と前提，ID の重複）で一致と改変の拒否を確かめる
- [x] #4 旧経路の試験がすべて通る（既存の動作を変えない）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1t2 の実装ができた（syncvectors-1.md）．Rust の item.rs と state.rs，fixtures/sync-v2，server の state.ts．Rust 1,137 件，Vitest 47 件，HTTP 17 件が成功．t1t3 の審査中．

2026-12-21: t1t3 の審査 3 回で受け入れ．origin/feat/sync-state-vectors 20c30714（f75f0754 の上に試験，実装，設計書 §1 と §7 単位 5 の 3 commit）．orchestrator の確認: 規約，Rust 1,137 件，server の Vitest 56 件と HTTP 17 件が成功．

2026-12-21: develop に統合（bb2156d5）．
<!-- SECTION:NOTES:END -->
