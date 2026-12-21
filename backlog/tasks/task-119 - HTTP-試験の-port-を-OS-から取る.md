---
id: TASK-119
title: HTTP 試験の port を OS から取る
status: Done
assignee: []
created_date: '2026-12-21T20:18:54Z'
updated_date: '2026-12-21T21:34:16Z'
labels: []
dependencies: []
ordinal: 125000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
18759 の固定で席が順番待ちになる．rust-http.mjs と checkpoint 試験を起こす側が空き port を OS から取り（listen 0），中継の起動設定（cloudflare.config.ts の origin）と cargo の両方へ ARARAT_SYNC_HTTP_PORT で渡す．Rust 側は未指定なら 18759．席ごとの番号の表は作らない（design，2026-12-22）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 npm test を 2 つ同時に別の worktree で流しても両方通る
- [x] #2 ARARAT_SYNC_HTTP_PORT 未指定の cargo の試験は 18759 を使う
- [x] #3 製品のコードと VM の手順は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: t1vc が実装（testport）．審査は review-2．

2026-12-22: t1vc の実装ができた（testport-1.md）．18759 を塞いだ状態と 2 写しの同時実行で npm test が成功，未指定時は 18759，規約が成功．inspector の既定 port 9229 も競合したので HTTP 試験の時だけ無効にした．review-2 が単位 9a の次に審査．

2026-12-22: review-2 の審査で受理（testport-review-1.md），指摘なし．orchestrator が commit して test/http-port-from-os に push（11fedc77）．npm test は終了 0（Node 4，Vitest 131，HTTP 24）．design の統合を待つ．

2026-12-22: design が develop に統合（merge e01774ee）．統合した木で npm test と core 1,208 件が成功．同時実行，未指定時の 18759，製品のコードに変更が無いことは review-2 が確認した（testport-review-1.md）．
<!-- SECTION:NOTES:END -->
