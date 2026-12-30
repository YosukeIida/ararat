---
id: TASK-168
title: DRM のサイトの再生だけを WebKit に任せ，ページの描画は Chromium のままにする
status: In Progress
assignee: []
created_date: '2026-12-23T23:57:49Z'
updated_date: '2026-12-30T23:01:04Z'
labels: []
dependencies: []
priority: medium
ordinal: 174000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Ararat の Chromium には Widevine の VMP 署名が無く，Spotify や Netflix は再生を拒否する見込みが高い．署名には費用と会社が要る．ページ，ログイン，拡張機能は Chromium のままにし，決めた DRM のサイトの動画と音声の復号と再生だけを，非表示の WKWebView（FairPlay）に任せる（Compass の方式）．Preview の公開後に始める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 一覧に無いサイトは，今までどおり Chromium で開く
- [ ] #2 Netflix，Spotify，Disney+ の再生，一時停止，シークが，Chromium のページの中でできる（owner の実機とアカウントで確認）
- [ ] #3 DRM のサイトでも，拡張機能と Chromium のログインが使える
- [ ] #4 復号の鍵の取得は，サイト自身のコードと Apple の FairPlay が行い，Ararat は鍵も復号した中身も保存しない
- [ ] #5 再生できないときは，利用者に分かる形で知らせる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: owner の希望は，描画を Chromium のままにすること．design も到達点として賛成．最初の段階は，Compass（BSD-3-Clause）の実装を Ararat のエンジンに載せる試作で，Spotify と Netflix の再生と，Chromium 本体の変更の量を確かめる．量が多すぎる，または再生できない時は止め，タブごと WebKit に替える方式（Cra，Bay，Ardia）にするかを owner に聞く．注意: 対象のサイトに Safari を名乗る．Apple の非公開 API を使う．Compass の記録では，試験中に Disney+ のアカウントが一時的に止められた．試作は，普段使うアカウントで行うかを owner に聞いてから行う．調査: knowledge の oss-arc-like-browsers-drm-playback-methods.md．docs/architecture.md の DRM の項も更新する．

### 担当の区別（Compass の実装を commit 647cb87e で確認，2026-12-24）

| 担当 | エンジン |
| --- | --- |
| サイトのページの読み込み，HTML・CSS・JavaScript，操作ボタンと字幕の描画 | Chromium |
| ログイン，Cookie，拡張機能，ライセンスの取得の通信 | Chromium（サイト自身のコード） |
| 再生位置，シーク，一時停止の状態 | Chromium の再生の処理が決め，WebKit に指示する |
| 暗号化された動画と音声の復号，デコード，音声の出力 | 非表示の WKWebView |
| 動画の画 | WebKit が作り，Chromium がページの video の位置と大きさに合わせて重ねる．操作ボタンはその上に出る |

- WKWebView が読み込むのは，video 要素 1 つだけの内蔵ページである．Netflix などのページは，WebKit では開かない．
- 音楽では画が無いので，WebKit の担当は復号と音声の出力だけになる．
- TASK-169 と，Cra などの方式は，ページの描画ごと WebKit に替える別の仕組みである．この task では作らない．

2026-12-27 保留: owner の判断待ち．Preview で再生できるようになった後も，この別方式が要るか．試作に使うアカウントはどれか

2026-12-27: owner の指摘: Spotify は今の方式では聞けないはず．訂正: Preview で再生できたのは Shaka のデモだけで，Spotify と Netflix を Ararat で試した記録は無い．owner に，手元の Preview で Spotify を試す手順と，だめなら試作を始めるかを聞いた

2026-12-27: owner が Ararat で Spotify を試した．widevine-license/v1/audio/license が 403 を繰り返し，再生できない．ライセンスの要求は送れているが，Spotify のサーバーが断っている（VMP 署名が無いことが原因の見込み．ほかの理由は未確認）．どの版で試したかは聞いていない

2026-12-27: 方式を比べた（docs/reviews/2026-12-27-drm-approach.ja.md．3 つのレビューは reports/drm-codex-final.txt，drm-fable-final.txt，drm-gemini2-final.txt）．共通: 映像（A2）は今は作らない，VMP 署名は問い合わせる価値がある．音だけの試作（A1）は意見が分かれた．owner の決定待ち

2026-12-27: owner の決定: 使い捨ての試作は作らない．Compass を読み切って設計を固めてから，専用の worktree で直接組み込む．設計を protected-media-design（Claude）に出した．書いた後，別の系統にレビューさせる．実装は Chromium 159 の後

2026-12-27: 設計ができた（pstack/protected-media-design/work，feb48f07，docs/protected-media.ja.md）．音だけなら，Chromium の patch 4 個・約 120 行と Ararat の層 約 3,500 行，非公開の API なしの見込み．orchestrator が読み，Astra（max）に反証させている．その後 owner に見せる

2026-12-27: Astra（max）の反証で，実装の前に直す指摘 7 件（鍵の要求が始まる前に失敗する組み合わせ 2 件，WebKit の接続先を限定できる根拠が無い，消去の漏れと別の保存領域の誤削除，曲送りの時の鍵の寿命など．reports/protected-media-review-final.txt）．Fable 5.2（protected-media-design-2）が直している

2026-12-27: 設計を直した（7347d027）．止める 7 件はすべて正しく，直すか別の形で解決した．区間は Chromium が取り，WebKit には通信させない（暗号化していない HLS で動くことを確認）．変わった所だけを再確認中（protected-media-review-2）．owner が先に決めるのは，確認に使うアカウントと，規約を読んだ上で進めるか

2026-12-27: 7347d027 の再確認（Astra xhigh）で，段階 3 の前に直す 7 件と，段階 4 の消去の 3 件（reports/protected-media-review-2-final.txt）．方式は維持できる．Fable 5.2（protected-media-design-3）がその箇所だけを直している

2026-12-27: 再確認の 10 件を直した設計を develop に入れた（docs/protected-media.ja.md，b1dacba9）．段階 1 は Chromium 159 の後に始められる．プロキシのプロファイルは最初は再生しない．段階 4 の前に，消し方（3.7 節）のレビューが要る．owner の返事待ち: 段階 1〜2 を作り，Spotify で試す前に止まる形でよいか

2026-12-28: owner の指示: 段階 1〜2 まで実装し，Spotify で試す前（段階 3）に聞く．段階 0〜1 を Claude（protected-media-1）に出した．build は chromium-build-159 の APFS の複製（chromium-build-drm）で行う．機能は既定で無効．次: 別の系統のレビュー → 段階 2

2026-12-28: 段階 0 と 1 ができた（079d1de45）．patch 4 つ・13 ファイル・89 行，足した製品のファイル 2,622 行，試験 1,795 行．unit 42，browser 20 が合格．機能は既定で無効で，製品には再生ページの登録が無い．Codex（protected-media-1-review）がレビュー中．通れば段階 2

2026-12-28: 段階 1 のレビューで，段階 2 の前に直す 3 件（同じ初期化データの曲送りで前の曲の session を区別できない，無効でも generateRequest('skd') の動きが変わる，準備中の曲送りで前の読み込みも送られる）と，段階 3 の前の 5 件（reports/protected-media-1-review-final.txt）．落ちる恐れとされた CHECK は macOS では着かない．protected-media-1b（Claude xhigh）が直している

2026-12-28: 段階 1 の指摘をすべて直した（c52f2a12a．unit 52，browser 29 が 3 回続けて合格）．直した所を Codex が確認中（protected-media-1b-review）．段階 2 を Claude（protected-media-2）に出した．段階 3（Spotify で試す）の前で止まり，owner に聞く

2026-12-28: 直しの確認で止める 2 件（履歴の復元で復元の context を共有したまま項目を破棄する．機能が無効でも通る．skd の判定が呼び出し元を見分けられない）．段階 2 の worker（protected-media-2）に，先に直すよう伝えた．develop には入っていない

2026-12-28: 段階 2 ができた（3abb06f7f）．本物の WebKit で，手元の HLS の再生，停止，シーク，曲送り，10 分を超える連続再生．WebKit からの接続 0 件．製品のコード 3,709 行，試験 3,979 行．unit 58，browser 55 が 8 回続けて合格．Codex（protected-media-2-review）がレビュー中．通ったら，段階 3（Spotify で試す）を owner に聞く

2026-12-28: 段階 2 のレビュー: 前の止める 2 件は解消．段階 3 の前に直す 5 件（手順書の記録に URL が残り得る，観測と中止の手順の不足，複数の鍵の要求の期限，失敗の後に残る待機など）．protected-media-2b（Claude xhigh）が直している

2026-12-28: 段階 3 の前の 5 件と，接続先・再生ページ・終了の検査を直した（d1f9432cb．unit 77，browser 72 が 3 回続けて合格．WebKit の process の接続 0 件．引数なしの起動時間に差なし）．Codex（protected-media-2b-review）が確認中．通ったら owner に聞くこと: アカウント，規約，試す間の WARP

2026-12-28: 確認で，段階 3 の前に直す物が 7 件（普段の Keychain への照会，記録に残るホスト名と数値，最初の失敗の後も鍵の処理が続く，手順の曖昧さなど）．決定: 段階 3 は，試すためだけの macOS ユーザーで行う．protected-media-2c（Claude xhigh）が手順書を作り直し，コードも直している

2026-12-28: 段階 3 を専用の macOS ユーザーで行う 20 手順にし，最初の失敗で起動全体を止める形にした（66f6d3435．unit 84，browser 78 が 3 回続けて合格．直しを 16 か所外すとそれぞれ落ちる．VM 27 で ⌘Q とプロファイルの削除を確認）．決定: 再送を 0 件にする中継は加えない．Codex（protected-media-2c-review，xhigh）が最後の確認中．owner に聞くこと: アカウント，規約，WARP（勧めはつないだまま）．署名・公証した確認用の build が要る

2026-12-28: 最後の確認で 10 点．この Mac に Ararat の管理設定と Time Machine の保存先が無いことを親が確かめ，2 点は解消．コード 2 点と手順の文に絞って protected-media-2d（Claude xhigh）が直している．終わったら親が手順を読み，owner に聞く（別のレビューは重ねない）

2026-12-28: 段階 1〜2 と，段階 3 の手順（docs/protected-media.ja.md の「段階3の手順」，20 手順）がそろった（branch pstack/protected-media-2d/work，e1f1bbeec．unit 86，browser 79 合格）．親が手順を通して読み，渡せると判断．**owner の返事待ち**: (6) 確認用の Spotify のアカウント，(7) 規約を読んだ上で進めるか，(9) WARP（勧めはつないだまま）．よければ，親が署名・公証した確認用の build と steps.md を /Users/Shared/ararat-trial に置く．それまで Spotify に接続しない．develop にはまだ入れていない

2026-12-28: owner が試すことを承認（「ためしてほしい」）．署名・公証した確認用のアプリ（エンジン 159.0.8154.113 (ararat 44254a5521ae)，CDHash 9802ee1b…）と steps.md を /Users/Shared/ararat-trial に置いた．最終の形で未起動だったので，手順 6〜9 を VM で先に試している．ログインと再生は owner

2026-12-28: owner は 20 手順の形を断り，Preview のようなアプリなら行うと答えた（相談用の session で本人の言葉を確認）．確認専用の Ararat Trial.app（bundle ID，データ，Keychain を分ける．開けば機能と記録が有効．判定は agent が記録から行う）に作り直し中（protected-media-3，Claude xhigh）．専用の macOS ユーザーと /Users/Shared/ararat-trial は取りやめ

2026-12-28: owner の決定で，Ararat Trial.app への作り直しは取り消し（着手直後に停止．変更なし）．今の確認用アプリを，相談用の session（t27t）がデータの場所を分け，mock Keychain で開き，owner はログインと再生だけを行う．記録は t27t が読む．17:38 起動，前半の途中．親が行き違いでアプリのフォルダを短い間動かし，17:39:17 までに戻した．後半の build は，前半の結果が届いてから

2026-12-28: 前半の 1 回目（t27t が開き，owner がログインと再生）は「観測できなかった」．source blob だけで，hls-data，playlist，key，stopped は無し．blob は 4 回とも document の 3〜6 秒後．原因と，次の 1 回で決着する記録を protected-media-blob（Claude xhigh）が調べている．見立てが付くまで owner に押し直しを頼まない

2026-12-28: 1 回目の見立て（protected-media-blob，26963e431）: com.apple.fps の問い合わせのうち cenc だけ，sinf だけ，映像を含む物を Ararat だけが断っていた（WebKit と Compass は受け付ける）→ 直した．Spotify がその形で尋ねたかは推測．次の 1 回で (a)〜(e) に決まるよう記録を足した．browser 84，unit 88 件合格．残した差: AudioVideoTracks，Safari を名乗る範囲（Compass は spotify.com 全部，Ararat は open.spotify.com だけ），同じサイトの iframe．新しい確認用アプリを作成中

2026-12-28: 直しと記録を入れた確認用アプリ（159.0.8154.113 (ararat 4861f3c407ce)，CDHash e7dd4c2b…，公証済み）を /Users/Shared/ararat-trial に置き，t27t に 2 回目（前半）を頼んだ

2026-12-28: 2 回目（前半）は (b)．クリックの後に WebKitMediaKeys を作り，source blob を設定して止まる（key-system，source-buffer，play，error は 0 件）．1 回目の後の見立ては支持されなかった．blob の正体（HLS の入った Blob か，MediaSource か）を手元の偽のサイトで切り分け，blob も扱う時の試作と規模を protected-media-blob2（Claude xhigh）が調べている．3 回目は owner に相談してから

2026-12-28: blob の切り分けが終わった（protected-media-blob2，33d922485．docs/protected-media.ja.md 5.4 節）．偽のページ 18 種類で，2 回目の記録と合う有力な形は『HLS のプレイリストを入れた Blob を <source> で渡す』（Ararat は data: だけを読むので止まる．推測）．MSE の可能性も残る．Spotify が変えた (A) の方が，見せ方の差 (B) より可能性が高い（見せ方が大きく違う Compass と Ardia がどちらも data: を記録）．公開の資料だけでは決まらない．直し: HLS の Blob も data: と同じ検査を通して読む（renderer に約 80 行，patch に 3 行）．Blob の中身の種類を記録に足し，記録つきの起動では前のタブを復元しない．browser と unit の 181 件が合格．MSE だった時の見積もりは，製品 約 1,250 行と patch 2 個．3 回目は owner に相談してから

2026-12-28: owner が 3 回目（前半）を承認（この session への直接の返事「行って良い」）．t27t に開いて案内するよう頼んだ．アプリは engine ea026ede3e87，CDHash aab28c94…

2026-12-28: **3 回目の前半は (e)**: Spotify は HLS のプレイリストを Blob で渡す（MSE ではない）．ホストは audio-ak.spotifycdn.com だけ，SAMPLE-AES と skd，区間は最大 163,033 バイト．後半に進まない条件には当たらない．後半の build を protected-media-second（Claude xhigh）が準備中．行うかは build の後に owner に聞く

2026-12-29: 後半の build ができた（protected-media-second，e042a9da7，engine ararat 84b6b25199d5．unit 89，browser 96 合格）．許可するホストは audio-ak.spotifycdn.com だけ．sessionId を Ararat だけが書き換えていた違いを直した（WebKit は空のまま）．署名と公証をしたアプリを作成中．後半を行うかは owner に聞く

2026-12-29: 後半の確認用アプリを /Users/Shared/ararat-trial に置いた（ararat 84b6b25199d5，CDHash b41a0420…，公証済み）．owner の返事待ち

2026-12-29: owner が後半（3 分より長い曲を 1 回，40 秒）を了解．t27t が確認用アプリを開き，owner が再生する

2026-12-29: **段階 3 合格**．Spotify の曲が Ararat のタブの中で 10 秒を過ぎても途切れず再生できた（鍵 usable=1，約 124 秒，拒否なし，owner が音を確認）．記録: reports/protected-media-trial-4-record.txt．次は段階 4（消し方）と 5（設定と通知）．進めるかと，owner が決める 5 つを聞いている

2026-12-29: **owner が案を承認（「進めてok」）**: 段階 4（保存と消し方），5（設定，通知，Site controls）へ進む．最初は無効で出す．Safari を名乗るのは再生のページだけ．プライベートウィンドウとプロキシのプロファイルでは再生しない．期間つきの消去でも再生用のデータは全部消す．Stable に出すのは段階 6 を Preview で合格した後．段階 6 の再生は，その時に改めて聞く．段階 4 を protected-media-store（Codex xhigh）に出した．branch は pstack/protected-media/work

2026-12-29: 段階 4 の決定: プロファイル削除の marked の意味は変えず，完了の判定に WebKit の削除の結果を加える．サイト単位の消去にも失敗の表示を付ける．永続の data store の検査は，VM の中だけで動く専用の検査を足す

2026-12-29: owner の新しい希望（t27t 経由）: Netflix，Disney+，Prime Video なども全ての画質で再生したい．t27t で方式を検討中．**owner が結論を決めるまで，映像の実装は始めない**

2026-12-29: 段階 4 の code を pstack/protected-media/work に合流（3ad681669）し，エンジンの build と試験を流している．その後，別の系統のレビュー

2026-12-29: 段階 4 が届いた（ba96d7ee6．Rust 1,420 件合格）．レビュー中（protected-media-store-review，Claude xhigh）．エンジンの build と試験も進行中

2026-12-29: 映像の方針を owner が決めた（decision-002）: ページは Chromium のまま，再生だけを WebKit に中継する．WebKit のページは，利用者が選ぶ予備．試作 317 → 318 の分だけ，映像の実装の保留を解いた．配信サービスでの確認と，develop に製品の code を入れる事は含まない

2026-12-29: 段階 4 のレビュー: 消しすぎる道は無し．止める指摘 1（無効の起動で Local State が壊れると，表示なしで残る）と，待つ上限など 3 件 → protected-media-store-2．段階 5 → protected-media-settings（どちらも Codex xhigh）．「全部消す」は Preview より先に入れる

2026-12-29: 段階 5 が届いた（protected-media-settings，9de6d71cc）．Settings › Websites に「Play Spotify with the macOS player」（既定は無効，再起動で反映，同期しない），理由 8 つの通知，Site controls，全部消す操作．Swift を流している．エンジンの試験と画面の写しは，段階 4 の仕上げと合わせてから

2026-12-29: 段階 4 の仕上げが届いた（protected-media-store-2，835f6cc64）．レビューの 4 件を直し，待つ上限（起動 5 秒，消去と削除 30 秒）を付けた．段階 5 と合わせて build と試験へ．残り: VM の vm-media-store.sh（ディスクに曲の区間が残るかを含む），直しの再レビュー，段階 5 のレビュー，画面の写し

2026-12-29: 段階 4 の直しと段階 5 のレビュー（reports/protected-media-review-5-final.txt）: 消し残しを成功と見せる道，消しすぎる道，無効の人への影響は無し．止める指摘は画面の文の 2 件（プロキシの勧め，消した後の表示）→ protected-media-notices（Codex xhigh）

2026-12-29: 画面の文と通知の直しが届き（7d54cead7），段階 4 と 5 が pstack/protected-media/work（ba0231e32，0.0.17 の束を含む）にそろった．エンジンの build と試験，Swift 全件を実行中．次: VM の vm-media-store.sh と画面の写し → owner に見せる

2026-12-29: **VM の確認で不合格**: 再生していない状態の Clear All と，プロファイルの削除の途中で終わった後の起動で，アプリが落ちる（WebKit の初期化が無い）．再生の直後の削除は「使用中」で失敗する．直しの案は VM で全ケース合格 → protected-media-store-3（Codex xhigh）．曲の区間はディスクに残らなかった．画面の写し: data/protected-vm/shots/

2026-12-29: 落ちる問題の直しが届いた（9504069f7）．WebKit を使う前に WKPreferences を main thread で 1 つ作り（公開のソースで，RunLoop の初期化がここで行われる事を確認），使用中の data store は 100 ms ごとに期限までやり直す．検査が終わらない「準備で停止」は原因が未確定で，記録を足した．pstack/protected-media/work に合流．build，試験，VM の全ケースのやり直しは，0.0.17 の計測と全検査の後

2026-12-29: 2 つの直しと 0.0.17 との合流のレビュー（reports/protected-media-review-6-final.txt）: Preview に入れてよい．止める指摘なし．段階 3 のやり直しは不要．残りの指摘（譲った要素の位置，消去の期限）→ protected-media-position（Codex xhigh）．**段階 6 で owner に確かめてもらう物に足す: 曲送り，自然に次の曲へ進む時，「前の曲」で先頭に戻る時**

2026-12-29: **VM のやり直しが合格**（protected-media-vm-2，d889d0023 の候補）: 21 ケースを元の台本のまま 1 回で合格，画面からの Clear All 6 回と起動 22 回で落ちた事は 0 回，曲の区間はディスクに残らない，0.0.17 からの更新で失われた物は無し，無効のままなら WebKit の process は 0．検査の「準備で停止」は，異常終了の後に macOS が出す画面が原因（TASK-320）．その後に合流した消去の順番の直しは，0.0.18 の候補で確かめる

2026-12-29: 0.0.18 の候補（e5e0a834d，engine 4C4C444F…A8）が合格（reports/upgrade-0018-final.txt）: 消去の 22 ケース，画面からの Clear All（続けて 3 回を含む），3 プロファイルの削除，0.0.16 と 0.0.17 からの更新で失われた物は無し，落ちた回数 0．次は VM の全検査（gate068）

2026-12-29: VM の全検査 gate068 が全項目合格し，**0.0.18-preview.1 を公開した**（9d54f58ae，engine 4C4C444F…A8，既定は無効）．Stable は 0.0.17 のまま．残り: 段階 6（owner に Preview で確かめてもらう．行う時を聞いている）

2026-12-31: owner が「Spotifyを1時間テストするっていうにはいったんskipで」と決めた．段階 6（1 時間の再生，10 曲の曲送り，再起動の後，クラッシュからの復帰）は保留．合格の扱いにはしない．owner から言われるまで時間を聞き直さない．この task は開いておく．

2026-12-31: 「Stable は段階 6 の後」の決まりを owner が取り下げた（「Spotifyをオフのまま試験的な機能として含め，次のStableの準備を始める」に「頼んでok」）．条件: 「Play Spotify with the macOS player」は既定でオフ．0.0.17 から更新した人もオフで，オフの時の再生と消去が今までと変わらない事を公開前の検査で確かめる．リリースノートに experimental と，長時間の再生は未確認である事を書く．README の「再生できません」は変えない．公開の前に，版，主な変更，検査の結果を owner に見せて聞く．

2026-12-31: data/protected-vm（~/.local/share/ararat-dev/）は，この task が終わったら消す．
<!-- SECTION:NOTES:END -->
