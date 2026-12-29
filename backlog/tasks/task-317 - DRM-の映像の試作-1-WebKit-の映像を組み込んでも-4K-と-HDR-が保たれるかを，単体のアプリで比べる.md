---
id: TASK-317
title: 'DRM の映像の試作 1: WebKit の映像を組み込んでも 4K と HDR が保たれるかを，単体のアプリで比べる'
status: Done
assignee: []
created_date: '2026-12-28T21:28:09Z'
updated_date: '2026-12-29T23:10:45Z'
labels: []
dependencies: []
references:
  - reports/2026-12-29-drm-video/fable.md
  - reports/2026-12-29-drm-video/codex.txt
priority: medium
ordinal: 323000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
決定 decision-002 の 1 つ目の試作．owner が承認した（2026-12-29）．Chromium の build を使わない単体の macOS アプリで，WKWebView の映像を別の画面に組み込んでも 4K と HDR が保たれるかを見て，合成の方法を選ぶ．

比べる方法:
- A（Compass の方法）: 画面の外の窓に置いた WKWebView の layer を，CAContext と CALayerHost で別の process の画面に出す．
- B（下に置く方法）: 同じ窓の中で，WKWebView をページの view の下に置き，一部が透明な layer の穴から見せる．

素材は，手元で作った暗号化なしの映像と，Apple が公開している試験用の配信だけを使う．配信サービスには接続しない．使い捨ての試作なので，製品のコードには入れない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A と B のそれぞれで，4K の SDR，4K の HDR10，Dolby Vision，E-AC-3 を再生し，WKWebView をそのまま表示した時と比べた結果がある
- [x] #2 画面に届いた画素数と，HDR の輝度の範囲（EDR）を，測った値で示す．測れない物は，owner に画面で見てもらう項目として分ける
- [x] #3 操作部に見立てた半透明の layer と角丸の切り抜きを上に重ねても，映像の画質が変わらないかを示す
- [x] #4 使った非公開の API を，A と B のそれぞれで一覧にする
- [x] #5 A と B のどちらで試作 2 に進むかの勧めと理由を，記録に残す．どちらも 4K か HDR を保てない時は，試作 2 に進まず owner に聞く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
暗号化された映像でも同じ結果になるかは，この試作では分からない．記録に未確認として書く

2026-12-29: 着手（drm-compose，Claude xhigh）．branch pstack/drm-compose/work．develop には入れない

2026-12-29: 途中の結果: この Mac の画面（3440×1440 で HDR は切，1920×1080）では，4K と HDR が画面に届くかを測れない．画面のロックで残りの測定が止まっている．復号は SDR，HDR10，Dolby Vision とも 4K で成功．A は HDR の判断をメインの画面で行う見込み（ソースを読んだ結果）で，B は見ている画面で決まる．owner に，HDR の設定，4K の画面，ロックの解除を確かめる

2026-12-29: 結論（drm-compose，a9fa71227．記録 docs/reviews/2026-12-29-drm-compose.ja.md）: **B で進める見込み**．4K の画素と 1.0 を超える値は，合成では A，B とも保たれた．B は WebKit の非公開の API が増えず，HDR を見ている画面で決める．弱点は，枠を動かした時に最大 3 px のずれ．**HDR の画面での測定が残り（OMEN の HDR を入にする必要がある），済むまで 318 を始めない**

2026-12-29 19:46: HDR を入れた OMEN で手順 1 を流し，合格．edr 2.43，基準と A と B の steps が同じ（20.062 まで），差は最大 0.061．取り込んだ値で，パネルの輝度は未確認．手順 2（見た目，全画面，Space）を t27t を通して owner に頼んだ

2026-12-30: 手順 2 を owner が HDR の OMEN で確認．並べた時は 3 つとも同じ，全画面では A だけ崩れ，B は基準と同じ．**B で 318 に進む．** Space の移動は返事に明記が無いので 318 で見る．未測定: パネルの輝度，4K の画面，MSE の E-AC-3 の波形，暗号化した映像，26.4
<!-- SECTION:NOTES:END -->
