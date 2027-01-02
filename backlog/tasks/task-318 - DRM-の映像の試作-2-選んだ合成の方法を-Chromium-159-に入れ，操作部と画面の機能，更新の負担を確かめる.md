---
id: TASK-318
title: 'DRM の映像の試作 2: 選んだ合成の方法を Chromium 159 に入れ，操作部と画面の機能，更新の負担を確かめる'
status: In Progress
assignee: []
created_date: '2026-12-28T21:28:13Z'
updated_date: '2027-01-02T03:10:36Z'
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
- [x] #2 字幕と操作ボタンが映像の上に出て，スクロール，分割表示，タブの切り替え，全画面，ピクチャーインピクチャーで映像の位置が合う．ずれは frame 数で示す
- [x] #3 4K と HDR10，Dolby Vision，E-AC-3 の結果を，試作 1 の値と比べて示す
- [x] #4 isTypeSupported と decodingInfo の答えを Safari の答えと並べ，対象外のページの答えが変わらない事を試験で示す
- [x] #5 映像のために増えた Chromium の patch の数，ファイル数，行数と，別の版のソースに当てた時に当たらない数を示す
- [x] #6 続けるか，止めるかの勧めを記録に残す．その後は，配信サービスで試す前に owner に聞く
- [ ] #7 負荷を測った表がある．browser，renderer，Chromium の GPU process，WebKit，WindowServer の CPU，GPU 時間，電力，メモリを，再生だけ，字幕と操作ボタンが動く時，ページの別の所が動き続ける時，スクロール中，全画面，一時停止中と隠れたタブで，同じ映像を Chromium だけで再生した時（できれば Safari も）と比べる
- [x] #8 保護された映像が無いページで，負荷が変わらない事を数字で示す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 317 の結論（A か B か，進めないか）を待つ．Spotify の段階 4 と 5 が済んだ code を土台にする

2026-12-30: B（ページの下に WKWebView を置く）で着手（branch pstack/drm-embed/work，develop には入れない，build は chromium-build-drm）．最初の単位は，手元の暗号化なしの MSE の映像が 1 本ページの中で流れる所まで．patch の大きさと位置のずれを見てから次を決める．全画面で Space を行き来した時の見え方も，この task で見る

2026-12-30: 負荷の条件を足した（owner の質問．t27t 経由）．特に見る点は，穴のために CA layer の経路を外れ，ページ全体を Skia で 1 枚に合成する見込みによる増え方（fable.md の 1 節の U の表）．317 の値は単体のアプリの物で，ページを描く分を含まない．最初の単位の後に測る

2026-12-30: 最初の単位が通った（branch pstack/drm-embed/work，ac6fa07cc．記録 docs/reviews/2026-12-30-drm-embed.ja.md）．手元の 4K の MSE の映像がページの中で WebKit によって流れ，再生，一時停止，シークが動く．スクロールのずれは 8,285 frame 中 4 frame．patch は 3 個，16 file，+159/-7．対象外のページは今までどおり Chromium が再生．画質の切り替えは未対応なので，#1 の印はその単位の後に見直す．次は drm-formats（HDR，Dolby Vision，E-AC-3，型の答え，画質の切り替え）と，全検査の後に drm-load（負荷）

2026-12-30: 2 つ目の単位（pstack/drm-formats/work，1a1403f98．記録 docs/reviews/2026-12-30-drm-formats.ja.md）．4K の SDR，HDR10，Dolby Vision 5 が，WKWebView だけの窓と全画素で一致（HDR が入の OMEN，EDR 2.43．取り込んだ値）．E-AC-3 5.1 と AAC の音つき．isTypeSupported と decodingInfo は 31 行とも Safari のエンジンと同じ．画質の切り替えも動く．4K の HEVC の SDR から同じ大きさの HDR10 は WebKit 自身が失敗する．patch は合わせて 5 個，+371/-21．未確認: 4K の切り替え後の全画素の比較（画面のロック待ち），5.1 の振り分けと音の波形．次: drm-screens（画面の機能）と drm-load（負荷）

2026-12-30 15:15: 4K の画質の切り替え（1080p → HDR10 → SDR → Dolby Vision 5）の後の画面も，WKWebView と全画素で一致（cbacfb21f）．途中の知らせ（drm-screens）: ピクチャーインピクチャーの窓に壁紙が映る．直す対象

2026-12-30: 3 つ目の単位（pstack/drm-screens/work，8f741cb70．記録 docs/reviews/2026-12-30-drm-screens.ja.md）．VM で，タブの切り替え，分割表示，全画面，Space の行き来，Peek，Little Window などが動く．PiP の窓に壁紙が映る不具合を，作りから起きない形に直した．直せない: filter と混ぜ方，回転と 3D，角丸の映像を別の映像に重ねる．試験 unit 116，browser 125 合格．心配: 対象のページは映像が無くても WebKit の process を 1 つ持つ．最初の isTypeSupported が約 0.9 秒止める．負荷が高い時に位置が遅れる．全画面と Space の切り替わりで映像が最大 0.19 秒抜ける

2026-12-30: 更新の負担（#5）: 映像の patch は 5 個，24 file，+493/-22．Chromium の main（162.0.8249，3 つ先の版）の同じ file に，ずれを許さずに当てると，82 か所のうち 11 か所が当たらない．うち 5 か所は Spotify の patch を先に当てていないためで，159 の元の file でも同じ．新しく当たらないのは多くて 6 か所，5 file（display.cc，media_source.cc，ca_layer_tree_coordinator.h と .mm，frame_data.h）．当たった所が正しく動くかと，build は確かめていない．道具: data/drm-port-check.py

2026-12-30 19:24: 負荷の途中の値（pstack/drm-load/work，0f2689d7c．記録 docs/reviews/2026-12-30-drm-embed-load.ja.md．3 回のうち 1 回目の全場面と，再生だけの 2 回目まで）．再生だけと一時停止は CPU も GPU 時間も増えない．字幕と操作部やページが動く時は CPU +4〜5 ポイント，スクロール中 +12，隠れたタブ（音あり）+7．GPU 時間は 0 から約 10 %．落ちた frame は 0．映像の無いページは増えない．メモリは止めた映像や隠れたタブで約 220〜250 MiB 多い．減らす案（未実装）: 穴を CA layer の経路で扱う，byte のまま渡す，隠れている間は映像を止める．残りは画面のロックが解けたら自動で測る（12/31 4:50 頃まで）

2026-12-30: 勧めの案: 続ける．理由: 画質が Safari のエンジンと一致，画面の機能が動く，patch 493 行で 3 つ先の版でも当たらないのは多くて 6 か所，見ているだけなら負荷が増えない．未確認で一番大きいのは，暗号化した映像が同じ経路で出るか．次は owner の了解が要る（配信サービス 1 つで，owner のアカウントで試す．最初の候補は Netflix．Disney+ は Compass の開発中にアカウントが一時的に止められた例がある）

2026-12-30 23:55: 負荷の最終の値（pstack/drm-load/work，16d45025d．記録 docs/reviews/2026-12-30-drm-embed-load.ja.md．3 回の中央値．親が生の記録から計算し直して 6 場面の一致を確認）．19:24 の途中の値のうち，CPU の増え方と「落ちた frame は 0」の根拠は取り消す（CPU % は core の clock で変わり，B のページ側の frame の数は実際より少なく出る）．見ているだけ: GPU 時間 0 のまま，CPU の電力 +0.04 W．字幕と操作部やページが動く時とスクロール中: GPU 時間 0 → 約 12 %，CPU と GPU の電力 +0.35〜0.49 W（ノートの動画再生を約 3 W とした目安で 12〜16 %）．隠れたタブ（音あり）: CPU 7 → 21 %．止めた映像と隠れたタブ: メモリ +210〜250 MiB．映像の無いページは増えない（#8）．欠けた frame は，窓の画素から番号を読んで 3 場面 11 回で 0．#7 は全画面が未測定なので印を付けない（owner の画面を使うため）．電池の実測，HDR の負荷も未測定．気付いた事: 再生開始から 1 秒で止めると WebKit の時刻が約 0.14 秒前（4 回とも．絵は見ていない）

2026-12-30: 勧め（#6）: 続ける．負荷が増えるのはページが動く間だけで，主な原因の GPU の経路には減らす案がある（未実装，効果は未確認）．配信サービスで試す前に owner に聞く（返事待ち）

2026-12-31: drm-compose，drm-embed，drm-formats，drm-screens，drm-load の worktree の vm-unit.sh と webstore-check.py は，まだ古い置き場（~/.config/herdr-agent-team）を指す．次に使う時は develop の fa4338926 を取り込む．

2026-12-31: owner が次の段階（暗号化した手元の素材の再生の試作）を了承（t27t の画面で確認）．drm-encrypted（Claude Opus xhigh）に出した．配信サービスには接続しない．実際のサービスで試す前にアカウントと規約を owner に改めて聞く

2026-12-31 20:33: 4 つ目の単位（pstack/drm-encrypted/work，9b17bbca5．記録 docs/reviews/2026-12-31-drm-encrypted.ja.md．develop には入れない）．手元の鍵で暗号化した HLS（AES-128 と SAMPLE-AES）が Ararat のページの中で復号されて再生でき，シーク，画質と鍵の交代，鍵の違いの error も動く．AES-128 は平文と全画素で一致．MSE は鍵の合図の往復まで（WebKit が Mac で MSE を復号する方式は FairPlay だけで，本物の証明書が要る）．FairPlay の復号は一度も動かしていない．SAMPLE-AES は VM の画面と取り込みで黒い（素の WebKit でも同じ）．次に要る事: owner が Mac の画面で小さい窓を 40 秒見て，SAMPLE-AES の絵が出るかを確かめる（記録の 7 節）．サービスを試す前に，アカウント，規約，試す範囲を owner に聞く．Apple との FairPlay の契約が要るかは未調査

2027-01-02: show-encrypted.sh の左の 3 段目（SAMPLE-AES）は，画面の取り込みでは紫（背景色），owner が送った画像では黒だった．右の canvas はどちらも絵が出ている（design からの連絡）．owner の画像が取り込みか肉眼の見え方かを design が聞いている．返事が来るまで，実機の画面に出ないとは結論しない．
<!-- SECTION:NOTES:END -->
