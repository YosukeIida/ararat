---
id: TASK-317
title: 'DRM の映像の試作 1: WebKit の映像を組み込んでも 4K と HDR が保たれるかを，単体のアプリで比べる'
status: In Progress
assignee: []
created_date: '2026-12-28T21:28:09Z'
updated_date: '2026-12-28T21:29:14Z'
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
- [ ] #1 A と B のそれぞれで，4K の SDR，4K の HDR10，Dolby Vision，E-AC-3 を再生し，WKWebView をそのまま表示した時と比べた結果がある
- [ ] #2 画面に届いた画素数と，HDR の輝度の範囲（EDR）を，測った値で示す．測れない物は，owner に画面で見てもらう項目として分ける
- [ ] #3 操作部に見立てた半透明の layer と角丸の切り抜きを上に重ねても，映像の画質が変わらないかを示す
- [ ] #4 使った非公開の API を，A と B のそれぞれで一覧にする
- [ ] #5 A と B のどちらで試作 2 に進むかの勧めと理由を，記録に残す．どちらも 4K か HDR を保てない時は，試作 2 に進まず owner に聞く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
暗号化された映像でも同じ結果になるかは，この試作では分からない．記録に未確認として書く

2026-12-29: 着手（drm-compose，Claude xhigh）．branch pstack/drm-compose/work．develop には入れない
<!-- SECTION:NOTES:END -->
