---
id: TASK-316
title: 保護された音の再生が，長い時間と曲送りの繰り返しでも安定する事を，手元の素材で示す
status: In Progress
assignee: []
created_date: '2026-12-28T19:52:16Z'
updated_date: '2026-12-28T20:51:13Z'
labels: []
dependencies: []
priority: medium
ordinal: 322000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の依頼（2026-12-29，t27t 経由）: Spotify が安定して再生できるかの調査を続けたい．アカウント無しでできる物を先に行う．Spotify への接続は段階 6 で owner に聞いてから．既にある結果: 10 分の連続再生（意図しない停止 0 回），シーク 0.25 秒，タブを隠した時，WebKit の異常終了からの復帰，鍵の交替（偽の再生ページ）．足りない物: 1 時間，曲送りの繰り返し，メモリの増え方，本物の再生ページでの長い時間のシーク．スリープは，手元の Mac を眠らせる必要があるので，段階 6 で owner に頼む
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 1 時間の連続の再生で，意図しない停止が 0 回，時刻の差が 1 秒以内
- [ ] #2 曲送りを 100 回続けても，最後の曲だけが鳴り，再生ページ，session，待っている要求が増え続けない
- [ ] #3 browser，renderer，WebKit の process のメモリが，曲送りと時間に比例して増え続けない（値を記録する）
- [ ] #4 WebKit の異常終了と，区間の遅れや失敗を途中に入れても，利用者の 1 回の操作で再生に戻る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 検査を protected-media-stability（Codex xhigh）に出した．流すのは，0.0.16 の全検査の後に親が行う

2026-12-29: 検査 7 件が届いた（48f1835e9．まだ build も実行もしていない）．60 分の再生，曲送り 100 回，鍵の交替 100 回（偽の再生ページ），遅れ・503・切断・異常終了からの復帰．メモリの傾きの暫定の合格値は 0.5 MiB/分と 0.3 MiB/回．0.0.16 の全検査の後に chromium-build-drm で流す
<!-- SECTION:NOTES:END -->
