---
id: TASK-318
title: 'DRM の映像の試作 2: 選んだ合成の方法を Chromium 159 に入れ，操作部と画面の機能，更新の負担を確かめる'
status: In Progress
assignee: []
created_date: '2026-12-28T21:28:13Z'
updated_date: '2026-12-30T06:17:25Z'
labels: []
dependencies:
  - TASK-317
references:
  - reports/2026-12-29-drm-video/fable.md
  - reports/2026-12-29-drm-video/codex.txt
priority: medium
ordinal: 324000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
決定 decision-002 の 2 つ目の試作．owner が承認した（2026-12-29）．試作 1 で選んだ合成の方法を Chromium 159 に入れ，ページの video の再生を WebKit に中継する．専用の branch で行い，develop には入れない．機能は既定で無効にする．

素材は手元の暗号化なしの映像だけを使う．配信サービスには接続しない．

分かっている事（ソースを読んだだけで，未実行）:
- B を選んだ時も viz の patch が要る．159 は映像の穴を白で塗る（skia_renderer.cc:1719-1727，2933-2941）．
- Mac の Dolby Vision と E-AC-3 は既定で無効（media_options.gni:73-75，97-98）．有効にしても，isTypeSupported，MediaCapabilities，key system の答えは別に直す必要がある．
- Prime Video は MSE ではなく HLS を直接渡すので，Spotify の経路に近い．MSE のサービスとは入口が違う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 MSE の映像を WebKit に中継し，再生，一時停止，シーク，画質の切り替えがページの中でできる
- [ ] #2 字幕と操作ボタンが映像の上に出て，スクロール，分割表示，タブの切り替え，全画面，ピクチャーインピクチャーで映像の位置が合う．ずれは frame 数で示す
- [ ] #3 4K と HDR10，Dolby Vision，E-AC-3 の結果を，試作 1 の値と比べて示す
- [x] #4 isTypeSupported と decodingInfo の答えを Safari の答えと並べ，対象外のページの答えが変わらない事を試験で示す
- [ ] #5 映像のために増えた Chromium の patch の数，ファイル数，行数と，別の版のソースに当てた時に当たらない数を示す
- [ ] #6 続けるか，止めるかの勧めを記録に残す．その後は，配信サービスで試す前に owner に聞く
- [ ] #7 負荷を測った表がある．browser，renderer，Chromium の GPU process，WebKit，WindowServer の CPU，GPU 時間，電力，メモリを，再生だけ，字幕と操作ボタンが動く時，ページの別の所が動き続ける時，スクロール中，全画面，一時停止中と隠れたタブで，同じ映像を Chromium だけで再生した時（できれば Safari も）と比べる
- [ ] #8 保護された映像が無いページで，負荷が変わらない事を数字で示す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 317 の結論（A か B か，進めないか）を待つ．Spotify の段階 4 と 5 が済んだ code を土台にする

2026-12-30: B（ページの下に WKWebView を置く）で着手（branch pstack/drm-embed/work，develop には入れない，build は chromium-build-drm）．最初の単位は，手元の暗号化なしの MSE の映像が 1 本ページの中で流れる所まで．patch の大きさと位置のずれを見てから次を決める．全画面で Space を行き来した時の見え方も，この task で見る

2026-12-30: 負荷の条件を足した（owner の質問．t27t 経由）．特に見る点は，穴のために CA layer の経路を外れ，ページ全体を Skia で 1 枚に合成する見込みによる増え方（fable.md の 1 節の U の表）．317 の値は単体のアプリの物で，ページを描く分を含まない．最初の単位の後に測る

2026-12-30: 最初の単位が通った（branch pstack/drm-embed/work，ac6fa07cc．記録 docs/reviews/2026-12-30-drm-embed.ja.md）．手元の 4K の MSE の映像がページの中で WebKit によって流れ，再生，一時停止，シークが動く．スクロールのずれは 8,285 frame 中 4 frame．patch は 3 個，16 file，+159/-7．対象外のページは今までどおり Chromium が再生．画質の切り替えは未対応なので，#1 の印はその単位の後に見直す．次は drm-formats（HDR，Dolby Vision，E-AC-3，型の答え，画質の切り替え）と，全検査の後に drm-load（負荷）

2026-12-30: 2 つ目の単位（pstack/drm-formats/work，1a1403f98．記録 docs/reviews/2026-12-30-drm-formats.ja.md）．4K の SDR，HDR10，Dolby Vision 5 が，WKWebView だけの窓と全画素で一致（HDR が入の OMEN，EDR 2.43．取り込んだ値）．E-AC-3 5.1 と AAC の音つき．isTypeSupported と decodingInfo は 31 行とも Safari のエンジンと同じ．画質の切り替えも動く．4K の HEVC の SDR から同じ大きさの HDR10 は WebKit 自身が失敗する．patch は合わせて 5 個，+371/-21．未確認: 4K の切り替え後の全画素の比較（画面のロック待ち），5.1 の振り分けと音の波形．次: drm-screens（画面の機能）と drm-load（負荷）

2026-12-30 15:15: 4K の画質の切り替え（1080p → HDR10 → SDR → Dolby Vision 5）の後の画面も，WKWebView と全画素で一致（cbacfb21f）．途中の知らせ（drm-screens）: ピクチャーインピクチャーの窓に壁紙が映る．直す対象
<!-- SECTION:NOTES:END -->
