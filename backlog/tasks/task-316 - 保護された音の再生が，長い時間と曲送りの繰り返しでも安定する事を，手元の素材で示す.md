---
id: TASK-316
title: 保護された音の再生が，長い時間と曲送りの繰り返しでも安定する事を，手元の素材で示す
status: Done
assignee: []
created_date: '2026-12-28T19:52:16Z'
updated_date: '2026-12-29T06:33:07Z'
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
- [x] #1 1 時間の連続の再生で，意図しない停止が 0 回，時刻の差が 1 秒以内
- [x] #2 曲送りを 100 回続けても，最後の曲だけが鳴り，再生ページ，session，待っている要求が増え続けない
- [x] #3 browser，renderer，WebKit の process のメモリが，曲送りと時間に比例して増え続けない（値を記録する）
- [x] #4 WebKit の異常終了と，区間の遅れや失敗を途中に入れても，利用者の 1 回の操作で再生に戻る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 検査を protected-media-stability（Codex xhigh）に出した．流すのは，0.0.16 の全検査の後に親が行う

2026-12-29: 検査 7 件が届いた（48f1835e9．まだ build も実行もしていない）．60 分の再生，曲送り 100 回，鍵の交替 100 回（偽の再生ページ），遅れ・503・切断・異常終了からの復帰．メモリの傾きの暫定の合格値は 0.5 MiB/分と 0.3 MiB/回．0.0.16 の全検査の後に chromium-build-drm で流す

2026-12-29: 手元の素材での結果（protected-media）: 遅れは自動で復帰，503・切断・WebKit の異常終了は読み込み直し 1 回で約 1.5 秒．曲送り 500 回は合格で，再生ページ，session，待っている要求は毎回元に戻る．**renderer のメモリが 1 回あたり約 0.09 MiB ずつ増え，500 回で 18 → 61 MB．落ち着いていない**（暫定の合格値 0.3 以下だが，増え続けるので合格にしない）．WebKit と GPU の process はほぼ一定．次: GC で戻るか，普通の Chromium の再生でも同じだけ増えるかを分ける．60 分の再生を実行中

2026-12-29: **67 分の連続再生が合格**: 意図しない停止 0 回，報告の間隔は最大 0.26 秒，時刻の差は最大 0.36 秒．メモリは browser 75→76，renderer 18→19，GPU 15→19 MB，WebKit は 30 MB まで増えて 19 MB に戻った．残るのは，曲送りで renderer が 1 回 0.09 MiB ずつ増える件 → protected-media-memory（Codex xhigh）．記録: data/protected-stability/

2026-12-29: 原因の候補を code で絞り，分ける検査が届いた（protected-media-memory，efd153dca）．有力なのは，ページが止めずに捨てた古い <audio> を Blink が持ち続ける事（html_media_element.cc）．(1) 今までの曲送り，(2) 前の要素を止めて音源を外す，(3) 普通の音の 3 条件で 500 回ずつ，GC の有無で測る

2026-12-29: 原因が分かった: 次の曲に譲られた前の <audio> が「再生中」のまま残る（GC の後も 500 個）．前の要素を止めると 0.0015 MiB/回，普通の音も増えない → 直しを protected-media-release（Codex xhigh）に出した

2026-12-29: 直しが届いた（13a799a2d）．次の曲に譲った時，前の要素をエラーでなく一時停止にして部品を放す．もう 1 度 play() すると，止めた位置から再開する．pstack/protected-media/work に合流．build と試験は，0.0.17 の起動時間の計測の後に親が流す

2026-12-29: 直した後の 500 回: renderer は 20.9 MiB で落ち着き（直す前 51.2），前の要素は 0 個，傾き 0.002 MiB/回（普通の音と同じ）．エンジンの試験の全件を 3 回続けて流した結果も記録（b7ipf3o5g）．記録: data/protected-stability/．残り: 0.0.18 の公開

2026-12-29: 0.0.18-preview.1 で公開した（9d54f58ae）
<!-- SECTION:NOTES:END -->
