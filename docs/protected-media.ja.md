# 保護されたメディアをAraratのタブの中で再生する設計

2026-12-27時点の設計である．実装はこの文書の後の単位で行う．

- 読み手は，方式と残る危険を判断するownerと，エンジンとSwiftの両方を実装するworkerである．Chromiumのmedia pipelineとEMEの用語は説明しない．
- ownerは末尾の「ownerが決める事」を決める．workerは7節の順に実装し，各段階の合格条件と止める条件で進退を判断する．
- 主張は次の2点である．Spotifyの音は，Compassの方式のうちURL playerの経路だけをAraratの層に書き直せば，Chromiumの14ファイル・約120行のpatchで組み込める見込みである．Spotifyが鍵を出すかと，アカウントへの影響は，ownerのアカウントで確認するまで確定しない．
- 対象外は，実装，VMP署名の取得，タブの描画ごとWebKitに替える方式，Spotify以外のサイトへの対応である．

この文書は，読んだだけの事と，動かして確認した事を分けて書く．節の中で断りが無い記述は，ソースを読んだ結果である．動かして確認した事は2.1節にまとめる．

パスの起点は次のとおりである．

| 表記 | 起点 |
| --- | --- |
| `media/webkit/…`，`patches/…`，`docs/design/…`，`ui/external_layer/…` | Compassの写し（commit 647cb87e，BSD-3-Clause，Chromium 159.0.8154.34が元） |
| `media/base/…`，`content/…`，`chrome/…`，`third_party/blink/…` | Chromiumのソース．行番号は158.0.8127.107のもの |
| `engine/…`，`macos/…`，`docs/architecture.md` | Ararat |

## 1. Compassの動き

### 1.1 processごとの役割

Compassは，ページの描画，ページのスクリプト，ライセンスサーバーとの通信をChromiumに残し，復号，デコード，音と映像の出力だけを，browser processが持つ非表示のWKWebViewに渡す．

| process | 持つ物 | 主なファイル |
| --- | --- | --- |
| renderer（サイトのページ） | Safariを名乗るためのスクリプト，URL用のdemuxer，WebKitを操作する`media::Renderer`，CDMの代理（`media::MojoCdm`） | `media/webkit/renderer/` |
| browser | 文書ごとの再生ページ（WKWebView），プレイヤー，CDM，User-Agentの上書き | `media/webkit/browser/` |
| WebKitのprocess群 | `webkit_player.html`の`<video>`．プレイリストの解釈，区間の取得，FairPlayの復号，音の出力 | `media/webkit/browser/webkit_player.html` |
| GPU（映像だけ） | 再生ページのlayerをページの穴の位置に表示する | `ui/external_layer/`，vizのpatch |

browserとWebKitの間は，`callAsyncJavaScript`で`relay(m)`を呼ぶ方向（`webkit_player_page.mm:445-455`）と，script message handlerで戻る方向（`:169-184`）の2本である．rendererとbrowserの間は`webkit_player.mojom`の3つのinterfaceである．

### 1.2 Spotifyの再生ボタンから音が出るまで

```mermaid
sequenceDiagram
    participant P as Spotifyのページ（renderer）
    participant M as Chromiumのpipeline（renderer）
    participant B as browser process
    participant W as 再生ページ（WKWebView）
    participant C as SpotifyのCDN
    participant L as Spotifyのライセンスサーバー
    P->>M: video.src = data:のHLSプレイリスト
    M->>M: FFmpegがHLSと判定し，URL用のdemuxerに切り替える
    M->>B: CreatePlayer(for_url)，Load(url)
    B->>W: relay({op: load})
    W->>C: 区間を直接取得する
    W-->>B: encrypted（skd）
    B-->>M: OnEncrypted
    M-->>P: encryptedイベント，Safariの層がwebkitneedkeyに変える
    P->>M: WebKitMediaKeys，createSession
    M->>B: CreateCdm，CreateSessionAndGenerateRequest(skd)
    B->>W: cdm.init，cdm.create
    W-->>B: cdm.message（鍵の要求）
    B-->>P: webkitkeymessage
    P->>L: 鍵の要求を送る（Chromiumの通信）
    L-->>P: 鍵の応答
    P->>B: session.update(鍵の応答)
    B->>W: cdm.update
    W-->>B: cdm.keys（usable），state
    B-->>M: OnStateChange
    M->>B: Seek，SetRate(1)
    B->>W: seek，rate
    W->>W: 復号して音を出す
```

| ステップ | 動き | 場所 |
| --- | --- | --- |
| 0 | main frameのnavigationの開始時に，一覧のサイトならタブのUser-AgentをSafariにする．client hintsは付けない | `media/webkit/browser/present_as_user_agent.cc:62-73`，`:39-51` |
| 1 | document startで，ページのスクリプトより前に`safari_page.js`を実行する．判定は，frameがSafariのUser-Agentでcommitしたかである | `media/webkit/renderer/safari_page.cc:18-24`，`:31-51`，`patches/chrome-renderer-chrome_content_renderer_client.cc.patch` |
| 2 | frameの鍵の方式からWidevineを外し，`com.apple.fps`を加える．サイトかどうかはbrowserに尋ねる | `media/webkit/renderer/webkit_renderer_hooks.cc:202-212`，`:261-275`，`media/webkit/browser/webkit_player_factory_impl.cc:120-126` |
| 3 | ページが，自分で作成したHLSプレイリストを`data:`のURLで`<video>`に設定する．`<video>`は文書に入らない | Spotify側の動作．Compassの記録は`docs/design/webkit-player.md:314-325`とcommit 5e4182ceの説明 |
| 4 | ChromiumのFFmpegDemuxerがHLSと判定し，pipelineを再起動する | `media/filters/ffmpeg_demuxer.cc:1272`，`media/filters/demuxer_manager.cc:114-115` |
| 5 | `DemuxerManager`が`data:`のURLを保持し，Chromium自身のHLS demuxerより前に，埋め込み側のdemuxerを試す | `patches/media-filters-demuxer_manager.cc.patch`の`SetLoadedUrl`と`CreateDemuxer`，設定は`webkit_renderer_hooks.cc:108-111` |
| 6 | `WebKitUrlDemuxer`が`Load(url)`を積み，`Initialize`でbrowserにプレイヤーを要求する | `media/webkit/renderer/webkit_url_demuxer.cc:85`，`:121-130`，`webkit_mse_relay.cc:56-67` |
| 7 | browserがサイトを再度確認し，文書の再生ページを取得または作成する | `webkit_player_factory_impl.cc:161-167`，`:79-85`，`webkit_player_page.mm:307-372` |
| 8 | URLの種類を検査し，再生ページの`<video>`に設定する．WebKitがプレイリストを解釈し，区間をCDNから直接取得する | `webkit_player_impl.cc:187-197`，`:32-41`，`webkit_player.html:387-389`，`:43-50` |
| 9 | WebKitが鍵を必要とし，`webkitneedkey`の初期化データがrendererに戻る | `webkit_player.html:98-103`，`webkit_player_impl.cc:254-261`，`webkit_url_demuxer.cc:259-267` |
| 10 | Chromiumの要素に`encrypted`（種類は`skd`）が発火し，Safariの層が`webkitneedkey`に変えて要素に渡す．Chromium自身が出したイベントだけを変える | `patches/media-base-eme_constants.*.patch`，`media/webkit/renderer/safari_page.js:379-390`，`:395-411` |
| 11 | ページが`new WebKitMediaKeys`と`createSession`を呼ぶ．Safariの層が`com.apple.fps`のMediaKeysを要求し，browserにCDMができる | `safari_page.js:320-330`，`webkit_cdm_factory.cc:101-114`，`webkit_player_factory_impl.cc:196-218`，`webkit_cdm.cc:105-119`，`webkit_player.html:237-250` |
| 12 | `createSession`のデータを鍵の方式と型の名前と一緒に包み，`skd`の要求としてCDMに渡す．再生ページがそれを開き，自分の`<video>`にWebKitの旧式のsessionを作成する | `safari_page.js:240-257`，`:264-271`，`:309`，`webkit_cdm.cc:170-199`，`webkit_player.html:80-97`，`:255-258`，`:327-355` |
| 13 | WebKitが鍵の要求を出し，ページの`webkitkeymessage`まで戻る．ページが自分でライセンスサーバーに送る．この通信はChromiumのネットワークを通るので，Cookieが付き，拡張機能が遮断できる | `webkit_player.html:340-343`，`webkit_cdm.cc:268-279`，`safari_page.js:289-295` |
| 14 | ページが鍵の応答を`update`に渡し，WebKitのsessionに届く．`webkitkeyadded`が戻る | `safari_page.js:214-224`，`webkit_cdm.cc:210-222`，`webkit_player.html:290-292`，`:344-346`，`webkit_cdm.cc:280-298`，`safari_page.js:296-308` |
| 15 | 再生ページが状態を送る．demuxerは，音だけの場合，十分なデータが届くまで初期化を完了しない | `webkit_player.html:485-507`，`webkit_player_impl.cc:209-253`，`webkit_url_demuxer.cc:192-229` |
| 16 | pipelineが，このdemuxerには埋め込み側のrendererが必要と判断し，`WebKitRenderer`を作成する | `patches/media-base-pipeline_impl.cc.patch`，`webkit_url_demuxer.cc:188-190`，`webkit_renderer.cc:41-54` |
| 17 | pipelineが開始位置へのシークと再生速度を指示し，再生ページが`video.play()`を呼ぶ | `webkit_renderer.cc:124-161`，`webkit_player.html:393-409` |
| 18 | 時刻は250 msごとの報告と，その間の外挿でChromiumの要素に反映する | `webkit_player.html:518`，`webkit_renderer.cc:169-176`，`:218-223` |
| 19 | 音が出ている間，タブを音が出ている状態にする | `webkit_player.html:502`，`webkit_player_impl.cc:157-165`，`:127-134` |

ステップ9から14の鍵の交換と，ステップ15の状態の報告は，どちらが先でも成り立つ作りである．Compassの記録では，Spotifyの曲は先頭の10秒が暗号化されていない（`docs/design/webkit-player.md:540-543`）．

### 1.3 再生中の操作と異常

| 操作 | 動き | 場所 |
| --- | --- | --- |
| 一時停止 | 要素の一時停止がpipelineの速度0になり，再生ページが`video.pause()`を呼ぶ | `webkit_renderer.cc:151-161`，`webkit_player.html:393-395` |
| シーク | `Flush`で止め，`StartPlayingFrom`で再生ページの`currentTime`を設定する．`seeked`の返事で再開する．demuxer側のシークは何もしない | `webkit_renderer.cc:108-149`，`webkit_url_demuxer.cc:132-136`，`webkit_player.html:401-409`，`:436-466`，`webkit_player_impl.cc:262-269` |
| 曲送り | ページが新しい`src`を設定する．新しいプレイヤーが同じ再生ページを引き継ぎ，`reset`で`<video>`と旧式の鍵を空にしてから`load`する | `webkit_player_impl.cc:76-81`，`webkit_player.html:379-390`，`:31-40`，`:58-65` |
| 曲の終わり | `ended`がpipelineの終了になる | `webkit_player.html:514`，`webkit_renderer.cc:256-266` |
| 音量と要素の消音 | 要素の音量が再生ページの`video.volume`になる．要素の消音は音量0として届く | `webkit_renderer.cc:163-167`，`webkit_player.html:411-413` |
| タブの消音 | タブの消音の変化を再生ページの`video.muted`に反映する．プレイヤーの作成時にも反映する | `webkit_player_impl.cc:86-91`，`webkit_player.html:414-417` |
| タブを閉じる，ページを離れる | 文書と一緒にCDMとプレイヤーが破棄され，参照が無くなった再生ページがWKWebViewを外す | `webkit_player_factory_impl.cc:69-101`，`:134-140`，`webkit_cdm.cc:121-129`，`webkit_player_page.mm:295-305` |
| back/forward cache | 文書が残る間，再生ページも残る．pipelineは一時停止でrendererを破棄し，その時に速度を0にする | `docs/design/webkit-player.md:444-445`，`webkit_renderer.cc:32-39` |
| rendererのクラッシュ | Mojoの切断でプレイヤーが破棄され，文書の破棄で再生ページも破棄される | `webkit_player_factory_impl.cc:220-227` |
| WebKitのweb content processの終了 | 再生ページを使えない状態にし，要素はデコードのエラーになる．CDMの要求は失敗し，sessionは閉じる．次の再生で新しい再生ページを作成する | `webkit_player_page.mm:232-236`，`:402-414`，`webkit_player_impl.cc:199-202`，`webkit_renderer.cc:268-270`，`webkit_cdm.cc:308-325`，`webkit_player_factory_impl.cc:79-85` |
| スリープ | 専用の処理は無い | `media/webkit/`にスリープと電源の処理は無い |
| ログインのページ | 一覧は`spotify.com`とその下のホスト全部なので，`accounts.spotify.com`もSafariを名乗る | `media/webkit/common/webkit_player_features.cc:30-60`，`:73-86` |

設計書と実装が食い違う所が4つある．Araratの設計は実装の側を前提にする．

- 設計書は，クラッシュが2回続いたらFairPlayを止めてWidevineに戻すと書く（`docs/design/webkit-player.md:283-286`）．実装は，毎回新しい再生ページを作成する．Widevineはステップ2で外してあるので，戻る先も無い．
- 設計書は，再生ページの通信をcontent rule listで全部遮断すると書く（`:269-270`）．実装にその処理は無い．navigationを止める処理だけがある（`webkit_player_page.mm:239-246`）．
- 設計書は，再生ページを`loadSimulatedRequest`でhttpsのoriginに読み込むと書く（`:267-269`）．実装は独自のschemeで読み込み，非公開の`_registerURLSchemeAsSecure:`で安全なcontextにする（`webkit_player_page.mm:330-341`，`:366-370`）．
- 設計書は，非公開のAPIとして`_setWindowOcclusionDetectionEnabled:`と`_setLegacyEncryptedMediaAPIEnabled:`を挙げ，1つでも無ければFairPlayを止めると書く（`:385-389`）．実装は`_setLegacyEncryptedMediaAPIEnabled:`を呼ばない．`_registerURLSchemeAsSecure:`が無くても記録を出して進み（`webkit_player_page.mm:336-341`），`_setWindowOcclusionDetectionEnabled:`が無い時だけ再生ページの作成に失敗する（`:354-358`）．

### 1.4 Netflixの映像が出るまで

NetflixはMSEを使うので，Spotifyと違う経路を通る．差は次のとおりである．

```mermaid
sequenceDiagram
    participant P as Netflixのページ（renderer）
    participant M as ChunkDemuxerと中継（renderer）
    participant B as browser process
    participant W as 再生ページ（WKWebView）
    participant G as GPU process
    P->>M: MediaSource，appendBuffer
    M->>M: Chromiumも解析する．操作とバイト列を保存する
    P->>M: setMediaKeys（com.apple.fps）
    M->>B: CreatePlayer(cdm_id)，保存した操作を再送する
    B->>W: add，append（バイト列は独自のschemeで取得する）
    B->>G: 穴のidとCAContextのidを登録する
    M->>M: 穴のframeを描く
    G->>G: 穴の位置にCALayerHostで再生ページのlayerを置く
    W-->>B: cdm.message（標準のEME）
    B-->>P: message，ページがライセンスサーバーに送る
```

| 違い | 動き | 場所 |
| --- | --- | --- |
| バイト列の中継 | `ChunkDemuxer`に観察者を加え，MSEの全操作を順番どおりに再生ページへ送る．CDMが設定されるまで，SourceBufferごとに64 MiBまで保存する | `patches/media-filters-chunk_demuxer.*.patch`，`media/webkit/renderer/webkit_mse_relay.cc:300-388`，`webkit_mse_relay.h:58` |
| バイト列の受け渡し | browserがバイト列を番号で保持し，再生ページが独自のschemeで取得する | `webkit_player_impl.cc:292-305`，`webkit_player_page.mm:162-166`，`:197-201`，`webkit_player.html:117-160` |
| rendererの選び方 | FairPlayのCDMのidを登録し，pipelineがそのCDMには埋め込み側のrendererを使う．再生中にCDMが設定された時はpipelineを再起動する | `webkit_cdm_factory.cc:37`，`webkit_renderer_hooks.cc:123-131`，`patches/media-base-cdm_context.*.patch`，`patches/third_party-blink-renderer-platform-media-web_media_player_impl.cc.patch` |
| 鍵 | 標準のEMEのsessionを，CDMの代理でそのまま中継する．sessionのidは再生ページが付ける | `webkit_player.html:259-288`，`:213-217` |
| 映像 | rendererが穴のframeを描き，GPU processが，その位置に再生ページのlayerを置く．再生ページのlayerは`CAContext`で別のprocessに渡す | `webkit_renderer.cc:272-280`，`webkit_player_factory_impl.cc:185-186`，`webkit_player_page.mm:361-365`，`:383-400`，`ui/external_layer/`，vizと`ui/accelerated_widget_mac`と`ui/gl`のpatch 10個 |
| Netflix固有 | デコードしたframeの数をpipelineに渡す（無いと約10秒で止まる）．`navigator.vendor`，`window.chrome`の削除，`WebKitMediaKeys`の存在をNetflixが見る．1080pには，MediaCapabilitiesの答えを変えるpatchが必要である | `webkit_renderer.cc:230-247`，`docs/design/webkit-player.md:224-227`，`:499-503`，`:512-517`，`patches/third_party-blink-renderer-modules-media_capabilities-media_capabilities.cc.patch` |
| ログイン | 別のブラウザとして来たsessionを，Netflixはsign outする | `docs/design/webkit-player.md:126-128` |

## 2. 確認した事と，読んでも確認できない事

### 2.1 動かして確認した事（2026-12-27）

1. WKWebViewの単体の確認．MacのOSはmacOS 27.2.1，確認用の実行ファイルはad-hoc署名のコマンドラインの実行ファイルである．無音のWAVを`<video>`で再生し，`loadSimulatedRequest`で`https://player.ararat.invalid/`に読み込んだ．

   | 条件 | 安全なcontext | `com.apple.fps`のMediaKeys | 6秒後の`currentTime` | 250 msのtimerの回数 |
   | --- | --- | --- | --- | --- |
   | 窓に入れない | はい | 作成できた | `play()`が完了しない | 計測できない |
   | 画面に出さない窓に入れる | はい | 作成できた | 5.82秒 | 10 |
   | 画面の外の窓を`orderFrontRegardless`で出す | はい | 作成できた | 5.82秒 | 11 |
   | 上に加えて`_setWindowOcclusionDetectionEnabled:NO` | はい | 作成できた | 5.82秒 | 24 |

   この結果から次の3点が分かる．
   - 公開のAPIの`loadSimulatedRequest`だけで安全なcontextになる．独自のschemeと`_registerURLSchemeAsSecure:`は，音だけの経路では不要である．
   - 音の再生には窓が必要だが，画面に出す必要は無い．非公開の`_setWindowOcclusionDetectionEnabled:`も不要である．無い場合はページが非表示の扱いになり，250 msのtimerが約0.6秒の間隔に落ちる．状態の報告が遅くなるだけで，音は止まらなかった．
   - `WebKitMediaKeys`，`ManagedMediaSource`，`com.apple.fps`と`com.apple.fps.1_0`（初期化データは`cenc`，`sinf`，`skd`）は，entitlementの無いprocessのWKWebViewに，設定を変えなくても存在する．Widevineは無い．
2. Compassの配布版（20261224.0134の`.dmg`，起動していない）の署名．Developer ID Applicationで署名し，hardened runtimeが有効で，公証のticketが付いている．entitlementsは，アプリの識別子，カメラやマイクなどの機器，`keychain-access-groups`だけで，FairPlayやWebKitに関する物は無い．frameworkの実行ファイルには`compass-webkit-player`，`_setWindowOcclusionDetectionEnabled:`，`_registerURLSchemeAsSecure:`の文字列がある．元のChromiumは159.0.8154.113である．
3. Compassのpatchの適用．WebKitでの再生に関係する43個を，変更の無いChromium 159.0.8154.112の該当ファイルに`git apply --check`で確認した．41個が適用でき，適用できないのは`toast_id.cc`と`toast_id.h`の2個である．この2個は通知の表示用で，Araratは使わない．
4. CompassのGitHub．issue 67件とpull request 27件に，DRM，Spotify，Netflix，WebKitの再生についての報告は無い．

1は暗号化していない音での結果である．FairPlayの鍵の取得と復号は確認していない．2は，Developer IDとhardened runtimeの組み合わせで出荷されている事実を示すが，その配布版でFairPlayが動く事を確認したものではない．

### 2.2 読んでも確認できない事

| 事 | 確認する最短の方法 | 成り立たなかった時の影響 |
| --- | --- | --- |
| Spotifyが今もSafari向けに`data:`のHLSと旧式のEMEを使い，FairPlayの鍵を出す | 7節の段階4．ownerのアカウントで1曲を30秒再生する | この方式は成り立たない．止める |
| Araratの署名（Developer ID，hardened runtime）でFairPlayの鍵が取得できる | 同じ段階4．Compassの配布版が同じ種類の署名で出荷されているので，成り立つ見込みである | 止める |
| Spotifyのアカウントに，追加の確認や制限が出ない | 段階4と段階5．普段使いでないアカウントで行う | 止める．同じアカウントで再試行しない |
| 窓を画面に出さない構成で，HLSとFairPlayの音が長時間続く | 段階2で暗号化していないHLSを10分，段階4でSpotifyを1時間再生する | 画面の外に出す構成，さらに`_setWindowOcclusionDetectionEnabled:`を使う構成に戻す．どちらもCompassが使っている構成である |
| FairPlayの端末の識別が，WebKitのdata storeのどの種類のデータに入るか | 段階3で，再生の前後と消去の後に，data storeのディレクトリの内容を比べる | 種類を指定した消去で消えない時は，全期間の消去でdata storeごと削除して作り直す |
| プライベートウィンドウの非永続のdata storeで，Spotifyが端末の上限に達しない | 段階5．プライベートウィンドウで10回開き直して再生する | プライベートウィンドウでは再生せず，理由を表示する |
| WebKitがmacOSのNow Playingに自分を登録し，メディアキーがWebKitに直接届く | 段階2．再生中にメディアキーとコントロールセンターを操作する | ページの表示と音が食い違う．3.6節の同期を加える |
| スリープからの復帰後に，要素の状態と音が一致する | 段階2．再生中に1分スリープさせる | 同じく3.6節の同期を加える |
| WebKitの通信がmacOSのシステムのプロキシを使い，Chromiumのプロキシの設定を使わない | 段階2．Chromiumにだけプロキシを設定し，区間の取得元を記録する | 4.1節の対策は，使わないという前提で書いてある．前提が外れても対策は害にならない |
| SpotifyのCDNのホスト名 | 段階4．プレイリストのURLのホストを記録する（鍵とトークンは記録しない） | 4.1節の許可するホストの一覧を作成できない．一覧ができるまで，httpsのURLだけを許可する |
| Spotifyが`ManagedMediaSource`，`navigator.vendor`，`window.chrome`を見るか | 段階5．5.2節の「不明」の項目を1つずつ外して再生する | 外せない項目はSafariの層に残す |
| Chromiumのrendererの選択を，patchなしの条件付きfactoryに替えられる | 段階2．暗号化していないHLSの音が出るかで分かる | Compassと同じpatch 3個（追加14行）に戻す |
| 別サイトのiframeのnavigationに，SafariのUser-AgentのHTTPヘッダーが付くか | 段階2．一覧のホストのページに別サイトのiframeを置き，届いたヘッダーを見る | 別サイトのiframeで，ヘッダーとJavaScriptの値が食い違う．5.1節に書く |
| 各サービスの利用規約が，Safariを名乗る再生を認めるか | 規約の本文をownerが読む | ownerの判断になる |

## 3. Araratの設計（音だけ）

### 3.1 方針

Compassのうち，Spotifyが実際に通る経路だけを持つ．MSEの中継，映像の穴，Widevineの失敗の検出と自動の切り替え，サイトごとの切り替え，Edgeを名乗る処理は持たない．

書き直す範囲は，次の基準で決める．

- Spotifyのページから見える動作（User-Agent，Safariの層が定義する物，鍵の方式，イベントの種類と順）は，Compassが2026-12-01に手で確認した構成から変えない．変える場合は，アカウントを使う段階5で1つずつ確認する．
- Chromiumの内部と，browserとWebKitの間だけで決まる動作は，Araratの決まりに合わせて書き直し，patchを減らす．減らした所には，Compassの形に戻す手順を書く．

### 3.2 加えるファイル

`engine/ararat/`に，既存の命名（`ararat_*.{cc,mm,h}`）で置く．行数は書き直した後の見積もりであり，実装で変わる．

| ファイル | 役割 | 元にするCompassのファイル | 見積もり |
| --- | --- | --- | --- |
| `ararat_protected_media.mojom` | rendererとbrowserの間のinterface．URLの読み込み，再生の操作，状態，鍵の要求の通知，CDMの作成 | `media/webkit/public/mojom/webkit_player.mojom` | 80行 |
| `ararat_protected_media_sites.{h,cc}` | 対象サイトの判定，SafariのUser-Agent，許可するメディアのホスト，プレイリストの検査 | `media/webkit/common/webkit_player_features.{h,cc}` | 200行 |
| `ararat_protected_media_user_agent.{h,cc}` | WebContentsごとの観察者．main frameのnavigationでUser-Agentを上書きし，一覧の外に出たら戻す | `media/webkit/browser/present_as_user_agent.{h,cc}` | 90行 |
| `ararat_protected_media_host.{h,cc}` | frameごとのMojoの窓口．文書ごとの再生ページとCDMを持つ．サイト，frame，プロキシ，設定を検査する | `media/webkit/browser/webkit_player_factory_impl.{h,cc}` | 220行 |
| `ararat_protected_media_player.{h,cc}` | プレイヤー1つ．URLの読み込み，速度，シーク，音量，タブの消音，音が出ている状態 | `media/webkit/browser/webkit_player_impl.{h,cc}` | 260行 |
| `ararat_protected_media_cdm.{h,cc}` | `media.mojom.ContentDecryptionModule`の実装．大きさと数の上限を持つ | `media/webkit/browser/webkit_cdm.{h,cc}` | 420行 |
| `ararat_protected_media_page.{h,mm}` | 非表示の窓，WKWebView，メッセージの往復，WebKitのprocessの終了の検出 | `media/webkit/browser/webkit_player_page.{h,mm}` | 330行 |
| `ararat_protected_media_page.html` | 再生ページ．URLの再生と旧式の鍵のsessionだけを持つ | `media/webkit/browser/webkit_player.html` | 260行 |
| `ararat_protected_media_data.{h,mm}` | プロファイルごとのWebKitのdata store．作成，消去，残った物の削除 | 新規 | 130行 |
| `ararat_protected_media_renderer.{h,cc}` | renderer processの側の登録．Safariの層の実行，鍵の方式の差し替え，rendererとdemuxerとCDMのfactoryの登録 | `media/webkit/renderer/webkit_renderer_hooks.{h,cc}`，`safari_page.{h,cc}`，`webkit_cdm_factory.{h,cc}` | 260行 |
| `ararat_protected_media_url_demuxer.{h,cc}` | 読まないdemuxer．メタデータが届くまで初期化を待つ | `media/webkit/renderer/webkit_url_demuxer.{h,cc}` | 300行 |
| `ararat_protected_media_media_renderer.{h,cc}` | `media::Renderer`．時刻の外挿，シーク，buffering stateと，browserへの接続 | `media/webkit/renderer/webkit_renderer.{h,cc}`，`webkit_mse_relay.{h,cc}`の`Connection` | 420行 |
| `ararat_fairplay_key_system_info.{h,cc}` | `com.apple.fps`の鍵の方式．初期化データは`skd`，コーデックはAAC | `media/webkit/renderer/fairplay_key_system_info.{h,cc}` | 120行 |
| `ararat_safari_page.js` | Safariの層．5.2節で必要と不明に分類した範囲 | `media/webkit/renderer/safari_page.js` | 420行 |

合計は約3,500行である．試験は別に約500行を見込む（Compassの`webkit_url_demuxer_unittest.cc`を元にしたdemuxerの試験，サイトの判定とプレイリストの検査の試験，CDMの上限の試験）．

### 3.3 Compassから写す物，書き直す物，捨てる物

| Compassの物 | 扱い | 理由 |
| --- | --- | --- |
| `safari_page.js`の旧式のEMEの部分 | 写す | Spotifyのページから見える動作を変えないため |
| `webkit_url_demuxer.*` | 写して削る | 音だけなので，映像のstreamと音声トラックの選択を外す |
| `webkit_cdm.*` | 写して足す | 大きさと数の上限，記録の制限を加える（4.3節，4.4節） |
| `fairplay_key_system_info.*` | 写して削る | `cenc`と`sinf`，映像のコーデックを外す |
| `webkit_player.html` | 書き直す | MSEの操作，標準のEMEのsession，バイト列の取得を外す |
| `webkit_player_page.mm` | 書き直す | 独自のscheme，`_registerURLSchemeAsSecure:`，`CAContext`，`orderFrontRegardless`，`_setWindowOcclusionDetectionEnabled:`を外す．2.1節の確認1による |
| `webkit_player_impl.*`，`webkit_player_factory_impl.*` | 書き直す | MSEの操作，GPUへの登録，開発用の全MSEの経路を外す．検査を加える（4.1節） |
| `webkit_renderer.*` | 書き直す | 穴のframe，frameの数，CDMのidの登録を外す |
| `webkit_mse_relay.*` | 接続の部分だけ書き直す | `ChunkDemuxer`の観察者と保存は映像用である |
| `present_as_user_agent.*` | 書き直す | Edgeを外す．付ける場所をタブからWebContents全部に変える（3.5節） |
| `webkit_renderer_hooks.*`，`safari_page.cc`，`webkit_cdm_factory.*` | 書き直す | Araratのhookの決まりに合わせる．WidevineWatchとPlayReadyを外す |
| `widevine_watch.*`，`protected_video_host.*` | 捨てる | Widevineが失敗したサイトを自動で一覧に加える機能は入れない |
| `webkit_player_pref.*`，サイト情報の行，設定の画面，通知のpill | 捨てる | 一覧は固定である．画面はSwiftで作成する |
| `edge_page.js`，`present_as_edge`の試験 | 捨てる | Windows用である |
| `ui/external_layer/`，vizなどのpatch | 今は持たない | 映像用である（6節） |

### 3.4 Chromiumのpatch

4つのpatchに分ける．追加の行数は見積もりである．「159での適用」は，Compassの同じファイルのpatchが159.0.8154.112に適用できたかである（2.1節の確認3）．Araratのhunkは書き直すので，実装の時に改めて確認する．

| patch | 触るファイル | 目的 | 追加 | 159での適用 |
| --- | --- | --- | --- | --- |
| `protected-media-skd-init-data.patch` | `media/base/eme_constants.{h,cc}`，`media/cdm/cdm_type_conversion.cc`，`components/cdm/renderer/external_clear_key_key_system_info.cc`，`third_party/blink/renderer/platform/media/web_content_decryption_module_session_impl.cc` | 初期化データの種類に`skd`を加える．ページに届く`encrypted`イベントの種類を，Compassと同じ`skd`にするためである | 16行 | 5個とも適用できた |
| `protected-media-hls-demuxer-hook.patch` | `media/filters/demuxer_manager.{h,cc}` | Chromium自身のHLS demuxerの前に，埋め込み側のdemuxerを試す．HLSの`data:`のURLを保持する | 65行 | 2個とも適用できた |
| `protected-media-renderer-hooks.patch` | `content/renderer/media/media_factory.cc`，`chrome/renderer/chrome_content_renderer_client.cc`，`chrome/renderer/BUILD.gn`，`media/mojo/clients/BUILD.gn` | rendererとCDMのfactoryを差し込むhook，鍵の方式の差し替え，Safariの層の実行 | 26行 | 4個とも適用できた |
| `protected-media-browser-hooks.patch` | `chrome/browser/chrome_browser_interface_binders.cc`，`chrome/browser/universal_web_contents_observers.cc`，`chrome/browser/browsing_data/chrome_browsing_data_remover_delegate.cc` | frameのMojoの窓口の登録，WebContentsの作成の通知，メディアのライセンスの消去の通知 | 14行 | 1個目は適用できた．残りの2個はCompassが触らないファイルで，未確認である |

合計は14ファイル，約120行である．Compassが同じ経路のために変更するChromiumのファイルは21個，追加は289行である（patchの行数を数えた．試験とAndroidのファイルを除く）．減らした所と，戻し方は次のとおりである．

- rendererの選択．Compassは`media/base/demuxer.{h,cc}`と`media/base/pipeline_impl.cc`にpatchを当て，demuxerが埋め込み側のrendererを要求する．Araratは，Chromiumに既にある条件付きのfactory（`RendererFactorySelector::AddConditionalFactory`）を使う．URL用のdemuxerを作成した時に立てる印を，同じプレイヤーの条件が読む．Compassも開発用の経路でこの仕組みを使っている（`webkit_renderer_hooks.cc:115-120`）．音が出なければ，Compassの3個（追加14行，159に適用できた）に戻す．
- CDMとrendererの対応．Compassは`media/base/cdm_context.{h,cc}`とBlinkの`web_media_player_impl.cc`にpatchを当てる．URLの再生では，鍵は再生ページの旧式のsessionに入り，要素のCDMの設定は再生ページで何もしない（`webkit_player.html:224-226`）．Araratのrendererは，設定されたCDMをそのまま受け入れる．
- `sinf`の初期化データ，MediaCapabilitiesの答え，AC-3，音声トラックの通知．どれも映像のサイト用である．
- タブへの取り付け．Compassは`chrome/browser/ui/tabs/tab_features.cc`の2か所に加える．Araratは`universal_web_contents_observers.cc`の1か所にする（3.5節）．

Araratの既存のpatchと同じファイルを触るのは，`chrome_browser_interface_binders.cc`（`disable-ai.patch`）と`chrome/renderer/BUILD.gn`（`disable-ai.patch`，`browser-tests-disabled-features.patch`）である．hunkの位置は重ならない見込みだが，159への更新の後の系列で確認する．

hookは，Araratの決まり（`engine/ararat/ararat_hooks.h`）どおり，Chromiumのファイルに`g_ararat_*`の関数ポインタを定義する．例外はrendererである．renderer processには，Araratのコードを呼ぶ箇所がまだ無いので，`chrome_content_renderer_client.cc`からAraratの関数を直接呼び，その中で`media_factory.cc`の関数ポインタを設定する．

### 3.5 Araratの各部との接続

| 接続先 | 設計 | 確認の状態 |
| --- | --- | --- |
| 窓のホスト | 再生ページは，browser processで1枚だけの，画面に出さない窓に置く．`ARWindowHost`は管理しない．`isVisible`が偽なので，表示中の窓を数える既存の処理（`macos/Sources/Ararat/main.swift:5018`など）には入らない | 画面に出さない窓で音が出る事は確認した（2.1節）．Araratの中では未確認 |
| タブ | 文書ごとに再生ページを1つ持つ．窓の間の移動ではWebContentsが変わらないので，再生は続く．タブの破棄と読み込み直しでは文書と一緒に破棄される | 読んだだけ |
| Peek | PeekのWebContentsはタブではない（`engine/ararat/ararat_window_host.mm:1764`，`:2016`）．User-Agentの観察者を，全WebContentsが通る`AttachUniversalWebContentsObservers`で付けるので，Peekにも付く（`chrome/browser/chrome_content_browser_client.cc:8870-8876`）．タブに昇格してもWebContentsは同じである | 読んだだけ |
| Little Window | popupの`Browser`のタブなので，通常のタブと同じである（`engine/ararat/ararat_window_host.mm:4533-4535`） | 読んだだけ |
| プライベートウィンドウ | off-the-recordのプロファイルごとに，非永続のdata storeを1つ持つ．プロファイルと一緒に破棄し，ディスクには何も残さない | 端末の上限は未確認（2.2節） |
| プロファイルの削除 | data storeの識別子は，プロファイルのパスから決まるUUIDにする．削除の完了時と，起動時に，登録されているプロファイルに対応しないdata storeを`removeDataStoreForIdentifier:`で削除する．起動時にも行うので，削除の途中で終了しても次の起動で消える | 未実装．データの消し方を変えるので，別のレビューが必要である |
| 閲覧データの消去 | Chromiumがメディアのライセンスを消す時（`chrome_browsing_data_remover_delegate.cc:1256-1257`）に，同じプロファイルのdata storeから，同じ期間のデータを消す．Chromiumのサイトのデータにはメディアのライセンスが入っているので（`chrome_browsing_data_remover_constants.h:61-74`），設定の消去（`engine/ararat/ararat_privacy.mm:155-185`）はこの箇所を通る．サイトを指定した消去では，対象に一覧のホストが入る時だけ消す．ほかの消去の経路（拡張機能のAPI，`Clear-Site-Data`ヘッダー）がメディアのライセンスを対象に含めるかは確認していない | 未実装．別のレビューが必要である |
| media card | Chromiumの要素は通常どおりMediaSessionに登録される．音が出ている状態は`WebContents::MarkAudible()`で作るので，media cardの条件（`engine/ararat/ararat_tab.mm:369-374`）を満たす見込みである．変更は加えない | 動かして確認する（7節の段階2） |
| 終了と復元 | 終了ではbrowser processと一緒にWKWebViewが終わる．復元はChromiumのタブの復元のままで，再生の状態は復元しない | 読んだだけ |
| 自動アーカイブ | coreは，最後に選んだ時刻だけで判定し，音が出ているかを見ない（`core/ararat-core/src/edit.rs:2101-2131`）．再生中のタブもアーカイブされ，その時に再生は止まる．Chromiumが再生するタブと同じ動作である | 読んだだけ．変更しない |
| 拡張機能 | ページへのスクリプトの注入と，ライセンスサーバーへの通信の遮断は，今と同じに動作する．メディアの区間の通信は遮断できない．要素から音を取り出す機能は，音がChromiumを通らないので動作しない | 4.1節 |

### 3.6 状態の同期（必要になった時だけ入れる）

Compassには，WebKitが自分で止まった時の処理が無い．メディアキーがWebKitに直接届く場合と，スリープでWebKitが止まる場合に，ページは再生中と表示し，音は止まる．2.2節の確認でこの食い違いが起きた時は，browserに次の処理を加える．

- 再生ページが，指示していない`pause`を報告したら，そのタブの`content::MediaSession`を`Suspend`する．要素が一時停止になり，ページの表示が合う．
- 指示していない`playing`を報告したら，`Resume`する．

この処理はpatchが不要である．食い違いが起きなければ入れない．

### 3.7 Swiftの画面と文

エンジンからアプリへの通知は1つだけ加える．タブと理由の2つを渡す．

| 理由 | 起きる時 | 英語の文 | 日本語の文 |
| --- | --- | --- | --- |
| 利用できない | 再生ページを作成できない | Spotify can’t play in Ararat on this Mac. | このMacのAraratでは，Spotifyを再生できません． |
| 鍵が届かない | 鍵の要求から15秒たっても鍵が使える状態にならない．またはWebKitが鍵のエラーを報告した | Spotify didn’t allow playback in Ararat. Open Spotify in Safari or the Spotify app. | Spotifyが再生を許可しませんでした．SafariかSpotifyのアプリで開いてください． |
| プロキシ | プロファイルがChromiumのプロキシを使っている | Spotify playback is off while this profile uses a proxy. | このプロファイルはプロキシを使っているため，Spotifyの再生を止めています． |
| WebKitが終了した | 再生中にWebKitのprocessが終了した | Playback stopped. Press play to try again. | 再生が止まりました．もう一度再生してください． |
| 許可していない通信先 | プレイリストが一覧に無いホストを含む | Spotify playback was blocked: unexpected media address. | 想定していない通信先が含まれていたため，Spotifyの再生を止めました． |

表示は2か所である．

- そのタブを表示している窓のtoast．既存の`SidebarContainerView.showToast`（`macos/Sources/AraratUI/SidebarContainerView.swift:533`）は2秒なので，5秒の表示を使う．
- Site controlsに1行．状態は「macOSのプレイヤーで再生している」「再生できなかった（理由）」の2つである．toastが消えた後も理由を確認できる．

設定には，Settings › Websitesに切り替えを1つ置く．名前は「Play Spotify with the macOS player」とし，説明に「Spotify sees Ararat as Safari on open.spotify.com.」と書く．既定値はownerが決める（末尾）．

## 4. 見つかっている穴の塞ぎ方

### 4.1 WebKitが直接通信する

区間の取得はWebKitが行う．Chromiumのネットワークを通らないので，拡張機能の遮断，Chromiumのプロキシの設定，Chromiumの接続先の検査が適用されない．Compassの試験は，WebKitがループバックのアドレスに届く事を前提にしている（`media/webkit/browser/webkit_player_browsertest.cc:180-186`）．

HLSの区間をChromiumの通信に通す方法は採らない．WKWebViewのHLSの再生では，区間の取得をアプリの側の読み込みに差し替える公開のAPIが見つかっていない（この文書では動かして確認していない）．差し替えるには，browser processがHTTPのサーバーになる必要がある．Compassの以前のbranchは，ループバックのサーバーでHLSを配る方式を作成し，コードの量を理由に捨てている（`docs/design/webkit-player.md:23-30`）．

代わりに，WebKitに渡す前にbrowserで検査する．

| 穴 | 塞ぎ方 |
| --- | --- |
| ページが任意のURLをWebKitに取得させる | `data:`のHLSプレイリストだけを受け取る．httpとhttpsのURLの直接の指定は拒否する．browserでプレイリストを行ごとに読み，区間と初期化のURLが全部httpsで，許可するホストの一覧にあり，鍵のURLが`skd:`である時だけ渡す．1つでも外れたら拒否し，理由を表示する |
| 社内や手元のアドレスへの接続 | 上のホストの一覧で塞ぐ．IPアドレスの直接の指定は一覧に入らない |
| 一覧の外のサイトのrendererが要求する | browserが，要求したframeがmain frameで，commitしたoriginが一覧のホストである事を検査する．rendererの申告は使わない．別サイトのiframeからの要求は拒否する |
| Chromiumのプロキシを通らない | プロファイルのプロキシの設定がシステムの設定でも直接の接続でもない時（固定のサーバー，PAC，拡張機能による設定）は，この再生を行わず，理由を表示する．その時のサイトの動作は今と同じである |
| 拡張機能の遮断が適用されない | 塞げない．対象は許可したホストへのメディアの区間だけである．ライセンスの通信とページの通信は，拡張機能が遮断できる．設定の説明に書く |
| 再生ページが別のページへ移動する，窓を開く | navigationを全部止める（Compassと同じ）．JavaScriptからの窓の作成を無効にする．再生ページには，サイトのスクリプトも内容も入らない |

許可するホストの一覧は，段階4でプレイリストを記録するまで作成できない（2.2節）．

### 4.2 非公開のAPIが無い時

音だけの設計は，非公開のAPIを使わない（2.1節の確認1）．使う公開のAPIは，`loadSimulatedRequest:responseHTML:`，`callAsyncJavaScript`，script message handler，`dataStoreForIdentifier:`，`removeDataStoreForIdentifier:`，`removeDataOfTypes:modifiedSince:`である．どれもmacOS 14で使える．

長時間の再生で音が止まり，`_setWindowOcclusionDetectionEnabled:`が必要になった時は，次のようにする．`respondsToSelector:`で確認し，無ければ再生ページを作成しない．サイトの判定は，再生ページを作成できるかをbrowserの起動時に1回確認した結果を含める．作成できないMacでは，Safariを名乗らず，Widevineも外さない．サイトの動作は今と同じになり，設定の画面に利用できないと表示する．

Compassは，再生ページを作成できなくてもSafariを名乗り，Widevineを外す．Araratは，再生できない時にサイトの動作を変えない．

### 4.3 端末の識別が残る

FairPlayの端末の識別は，プロファイルごとのWebKitのdata storeに残る（`docs/design/webkit-player.md:494-498`）．場所はChromiumのプロファイルのディレクトリの外である．Compassに削除の処理は無い．

- プロファイルの削除と，閲覧データの消去で消す（3.5節）．
- data storeにCookieを保存しない設定にする（`WKHTTPCookieStore`のCookieの方針）．CDNが返すCookieを残さないためである．CDNがCookieを必要とする場合は，この設定を外す（段階4で分かる）．
- プライベートウィンドウは非永続のdata storeにする．
- この再生を一度も使わないプロファイルには，data storeを作成しない．

端末の識別が，種類を指定した消去で消えるかは未確認である（2.2節）．

### 4.4 記録に鍵の応答が出る

Compassは，`--v=1`の時，browserと再生ページの間のメッセージを全文で記録する（`webkit_player_page.mm:418`，`:439-440`）．鍵の要求と鍵の応答が入る．Araratは，操作の名前とバイト数だけを記録し，内容は記録しない．再生ページの`log`のメッセージも，数値だけを通す．

鍵と，復号した内容は，Araratのprocessを通らない．鍵の応答はbrowser processのメモリを通過するが，保存しない．

### 4.5 悪いページが大きいデータや多くの要求を送る

rendererは信頼しない．Blinkの上限（`media/base/limits.h:68-74`）はrendererの中の検査なので，browserで同じ値を検査する．

| 対象 | 上限 | 超えた時 |
| --- | --- | --- |
| プレイリストの`data:`のURL | 1 MiB | 読み込みを拒否する |
| 初期化データ | 64 KiB | sessionの作成を拒否する |
| 鍵の応答 | 64 KiB | `update`を拒否する |
| サーバーの証明書 | 16 KiB | 拒否する |
| 文書ごとのCDM | 8 | 作成を拒否する |
| CDMごとのsession | 64 | `QuotaExceededError`で拒否する |
| 返事を待つシークと要求 | 各64 | 古い物から完了させる |
| 再生ページの読み込み前に待たせるメッセージ | 256 | 再生ページを破棄し，エラーにする |
| 文書ごとの再生ページ | 1 | 共有する |
| 再生ページの再作成 | 1分に3回 | その文書では作成しない．理由を表示する |

Compassにはこれらの上限が無い．映像の経路にある，取得されないバイト列が残る問題（`webkit_player_page.mm:162-166`）は，音だけの設計には無い．

sessionの上限64は見積もりである．Spotifyが曲ごとにsessionを作成して閉じない場合に，長時間の再生で達する可能性がある．段階5で数を記録する．

## 5. Safariを名乗る範囲

### 5.1 ドメイン，パス，ログインのページ，iframe

| 範囲 | 設計 | 理由 |
| --- | --- | --- |
| ドメイン | `open.spotify.com`だけ．httpsだけ | Compassは`spotify.com`全部である．狭くする理由は，ログインのページの行に書く |
| パス | 区別しない | プレイヤーは1つのページの中で画面を切り替えるので，パスで分けても効かない |
| ログインのページ | `accounts.spotify.com`は名乗らない | 不正の検出が最も強い所で，User-AgentだけがSafariでほかの特徴がChromiumという食い違いを見せないため．代わりに，ログインとプレイヤーでUser-Agentが変わる |
| 一覧のホストへのリダイレクト | commitしたURLが一覧のホストで，上書きが付いていなければ，上書きを付けて1回読み込み直す | 上書きはnavigationの開始時にしか設定できない（`content/public/browser/navigation_handle.h:732-734`） |
| 同じサイトのiframe | 同じprocessのframeは，main frameと同じくSafariを名乗り，Safariの層も入る | Chromiumの作りである（`content/renderer/render_frame_impl.cc:5068-5084`） |
| 別サイトのiframe | JavaScriptから見えるUser-Agentは変わらない．Safariの層は入らない．鍵の方式も変えない | 同じ箇所．main frameが別のprocessにある時，上書きは使われない．HTTPのヘッダーは未確認である（2.2節） |
| ほかのサイトに埋め込まれたSpotify | 変えない | main frameが一覧のホストでない |

鍵の方式の差し替えは，Compassと違い，browserに尋ねずにframeがSafariを名乗っているかで決める．別サイトのiframeからWidevineを外さないためである．browserは，CDMとプレイヤーの作成の時にサイトを検査する．

この判定には限界がある．Chromiumは鍵の方式をRenderFrameごとに1回だけ計算する（`content/renderer/media/media_factory.cc:804-812`）．同じRenderFrameが一覧の外のページに再利用された場合，そのページでWidevineが外れたままになる可能性がある．再利用が起きるかは，段階1で，一覧のホストから別のサイトへ移動してWidevineの有無を確認する．起きる時は，commitのたびに計算し直す処理を加える．

ログインのページを外す設計は，Compassが確認した構成と違う．Spotifyが，別のブラウザとして来たsessionを拒否する場合は，段階4で分かる．その時は`spotify.com`全部に広げるかを，ownerが決める．

### 5.2 `safari_page.js`の行ごとの分類

「必要」は，Compassの記録か，1.2節の経路から，Spotifyの再生に使われると分かる項目である．「不要」は，コードから，Spotifyの経路で実行されないと分かる項目である．「不明」は，Spotifyのページが見るかどうかを，接続せずに判断できない項目である．

| 行 | 内容 | 分類 | 根拠 |
| --- | --- | --- | --- |
| 31-38 | `navigator.vendor`をAppleの値にする | 不明 | NetflixとPrime Video用と書かれている．Spotifyが見るかは分からない |
| 39-41 | `window.chrome`を消す | 不明 | 同上．消すと，`window.chrome`を使うページ内の処理に影響する可能性がある |
| 43-49，418-539 | `ManagedMediaSource`を加える | 不明 | discovery+用と書かれている．Spotifyがこれを見てMSEの経路を選ぶ可能性がある．本物のSafariには存在する（2.1節） |
| 51-72 | discovery+とPrime Videoが保存した値を消す | 不要 | ホスト名で分岐し，Spotifyは対象でない |
| 74-85 | `getStartDate()` | 不明 | Prime Video用と書かれている．本物のSafariには存在する |
| 86-92 | `fastSeek()` | 不明 | 同上．Spotifyがシークに使う可能性がある |
| 94-121 | 旧式のEMEの準備，鍵の方式と型の判定 | 必要 | Spotifyは`WebKitMediaKeys`だけを使う（commit 5e4182ce） |
| 122-157 | イベントの属性とバイト列の補助 | 必要 | 旧式のsessionとイベントが使う |
| 159-187 | `createSession`のデータをAppleのサンプルの形式で解析する処理と，初期化データの種類の記録 | 不要 | `skd`の要求では使わない（`:265-271`）．MSEのサイト用である |
| 189-234 | `WebKitMediaKeyError`，`WebKitMediaKeySession` | 必要 | 鍵の要求と応答の中継 |
| 236-262 | `skd`の要求を包む | 必要 | 再生ページが開く形式（`webkit_player.html:80-97`） |
| 264-318 | sessionの作成．`skd`でない分岐（266-271の一部） | 必要．`skd`でない分岐は不要 | 同上 |
| 320-349 | `WebKitMediaKeys` | 必要 | ページが直接呼ぶ |
| 351-373 | `webkitKeys`，`webkitSetMediaKeys` | 必要 | ページが直接呼ぶ |
| 374-411 | `encrypted`を`webkitneedkey`に変える．文書の外の要素にも付ける | 必要 | Spotifyのために加えた部分である（commit 5e4182ce） |
| 413-416 | 3つのクラスを`window`に公開する | 必要 | ページが存在を確認する |

最初の実装には，「必要」と「不明」を入れる．Compassが確認した構成と同じにするためである．段階5で「不明」を1つずつ外し，再生が変わらない項目を削除する．`safari_page.cc`の`AudioVideoTracks`の有効化（`:48`）も「不明」として同じ扱いにする．

## 6. 映像を加える時の追加

今は作成しない．加える時に増える物を一覧にする．

| 種類 | 増える物 | 159での適用 |
| --- | --- | --- |
| MSEの中継 | `media/filters/chunk_demuxer.{h,cc}`のpatch（追加129行），`webkit_mse_relay.*`の観察者と保存，再生ページのMSEの操作，独自のschemeとバイト列の受け渡し | 適用できた |
| CDMとrenderer | `media/base/cdm_context.{h,cc}`（43行），`web_media_player_impl.cc`（17行），`pipeline_impl.cc`と`demuxer.{h,cc}`（14行），`sinf`の初期化データ，標準のEMEのsession | 適用できた |
| 映像の合成 | `components/viz/service/display/`の5個と`display_embedder/output_presenter_gl.cc`（計200行），`ui/accelerated_widget_mac/`の3個（57行），`ui/gl/ca_renderer_layer_params.h`（4行），`chrome/gpu/`の2個（18行），`ui/external_layer/`（約300行） | 適用できた．先行のレビューでは，このうち6個が158.0.8127.107に適用できなかった |
| サイトの対応 | MediaCapabilitiesのpatch（8行），frameの数の報告，`media_options.gni`のAC-3（6行），Safariの層の残り，サイトごとの確認 | 適用できた |
| 非公開のAPI | `CAContext`と`CALayerHost`（Chromiumが既に使っている），`_setWindowOcclusionDetectionEnabled:`．映像は，画面に出ている窓と描画が必要なので，音だけの構成では足りない見込みである | 未確認 |

patchは22ファイル，追加は約500行増える．映像の合成のpatchは159向けに書かれており，vizの3個，`ui/accelerated_widget_mac`の2個，`ui/gl`の1個が158に適用できなかった（2026-12-27の先行のレビューの結果で，この文書では再実行していない）．メジャーバージョンが1つ違うだけで該当箇所に上流の変更が入るので，Chromiumの更新のたびに手作業で修正する前提になる．

音だけの設計のうち，映像でもそのまま使う物は，サイトの判定，User-Agentの観察者，CDM，data storeとその消去，通知，上限である．書き直す物は，再生ページとその窓，プレイヤー，rendererである．映像を加える時に，今は使わない抽象を先に入れておく所は無い．

Araratの描画（C1，タブのviewをページのカードに置く方式．`docs/architecture.md:106-110`）で未確定の所は次のとおりである．

- C1でも，タブごとにChromiumのcompositorがあり，穴の合成はその下のCA layerで行う．窓の作りの違いだけで動かなくなる根拠は見つかっていない．ただし動かして確認していない．
- AraratのPiPは専用のwidgetである（`engine/ararat/ararat_video_overlay_window.cc:60`）．1つの`CAContext`を2つの`CALayerHost`で同時に表示できるかは，Compassでも未確認である（`docs/design/webkit-player.md:410-412`）．
- 分割の切り抜き，タブを隠した時のcompositorの再作成，画面の取り込み（`engine/ararat/ararat_capture.mm`）での映像の扱いは未確認である．
- タブの切り替えの時間（C1を選んだ条件）への影響は未計測である．

## 7. 実装の順

失敗が早く分かる順に並べる．段階0から段階3はアカウントが不要である．

| 段階 | 内容 | 合格条件 | アカウント | 止める条件 |
| --- | --- | --- | --- | --- |
| 0 | Chromium 159への更新が済んだエンジンで，4つのpatchの枠だけを入れる．hookは未設定のままにする | buildが通る．既存の検査が変わらない | 不要 | patchが14ファイルを超える．vizに触る必要が出る |
| 1 | rendererの側．Safariの層，鍵の方式，URL用のdemuxer，renderer．browserの側は，サイトの判定とUser-Agentだけ | 検査用のホストで，`navigator.userAgent`と`WebKitMediaKeys`がSafariのものになる．一覧の外のページ，別サイトのiframe，ほかのプロファイルで何も変わらない | 不要 | 一覧の外のページに変化が出て，1日で直らない |
| 2 | 再生ページ，プレイヤー，プレイリストの検査．暗号化していないHLSの音を再生する | 音が出る．シーク，一時停止，曲送り，消音，タブを閉じる，WebKitの終了からの回復，media card，10分の連続再生，スリープと復帰，メディアキーが，3.5節と3.6節のとおりに動く | 不要 | 画面に出さない窓でも，画面の外の窓でも，`_setWindowOcclusionDetectionEnabled:`を使っても音が続かない |
| 3 | CDM，data store，閲覧データの消去，プロファイルの削除，プライベートウィンドウ，上限，通知の文，設定の切り替え | 偽の再生ページで，鍵の要求と応答が往復する．消去と削除の後に，data storeのディレクトリが残らない．上限を超えた要求が拒否される．理由ごとの文が表示される | 不要 | 消去の後にデータが残り，data storeごとの削除でも消えない |
| 4 | ownerのアカウント（普段使いでないもの）で，Spotifyを1曲再生する．プレイリストのホストを記録する | 10秒を超えて音が続く．30秒再生できる | 必要 | 鍵が拒否される．ログインで追加の確認か制限が出る．その場合，同じアカウントで再試行しない |
| 5 | 同じアカウントで，1時間の連続再生，曲送り，シーク，再起動の後の再生，プライベートウィンドウ，5.2節の「不明」の項目の削除，sessionの数の記録 | 1時間止まらない．制限が出ない | 必要 | 制限が出る．1時間のうちに止まり，原因がSpotifyの側にある |
| 6 | 全部の検査とVMの検査を流し，Previewで既定値をownerの決定に合わせる | VMの検査が通る | 不要 | なし |

段階3は，データの消し方を変えるので，別のレビューを受ける（`AGENTS.md`）．段階4と段階5は，ownerの操作が必要である．

段階1から段階3の検査では，実際のSpotifyに接続しない．`--ararat-check`か`--ararat-screen`の時だけ有効な切り替えで，一覧のホストを手元のサーバーに向け，許可するメディアのホストに手元のアドレスを加える．検査以外の起動では，この切り替えを拒否する（`engine/ararat/ararat_privacy.mm:46-51`と同じ決まり）．

## 8. 検査と保守

### 8.1 自動の検査で確認できる所と，ownerの手での確認が必要な所

| 対象 | 自動の検査 | ownerの手 |
| --- | --- | --- |
| サイトの判定，プレイリストの検査，上限，demuxerの初期化 | エンジンのunit test | 不要 |
| User-Agent，Safariの層，一覧の外で変わらない事 | `--ararat-check`の新しい検査（手元のサーバー） | 不要 |
| 暗号化していないHLSの再生，シーク，消音，media card，WebKitの終了からの回復 | `--ararat-screen`の新しい検査．VMで音の出力が無い場合は，時刻の進みで判定する | VMで再生できない時は，ホストのMacで1回 |
| 閲覧データの消去，プロファイルの削除 | 既存のProfile deletionの検査（`docs/vm-checks.md`）に，data storeのディレクトリの確認を加える．閲覧データの消去は，新しい検査で確認する | 不要 |
| 通知の文と設定の画面 | 既存の検査（`macos/Sources/Ararat/ToastsCheck.swift`，`SiteControlsCheck.swift`，`SettingsScreenCheck.swift`）に加える | 不要 |
| FairPlayの鍵の取得，Spotifyの実際の再生，アカウントへの影響 | できない．アカウントとライセンスサーバーが必要である．VMではFairPlayが動かない見込みである | 必要（段階4，段階5） |
| スリープ，メディアキー，Now Playing | できない | 必要（段階2） |
| 1時間の連続再生 | できない | 必要（段階5） |

### 8.2 保守の見積もり

| 時 | 確認する物 |
| --- | --- |
| Chromiumの更新のたび | 4つのpatch（14ファイル）が適用できるか．unit testと2つの検査．先行のレビューの計数では，同じ経路のCompassのpatch 21ファイルのうち，156から157で6ファイル，157から158で9ファイルに上流の変更があった．変更があったファイルの数であり，適用できなかった数ではない |
| Chromiumの更新のたび（手） | 初期化データの種類を全部並べる`switch`が増えていないか（buildのエラーで分かる）．`DemuxerManager`のHLSの分岐，`MediaFactory`のfactoryの作成，`RunScriptsAtDocumentStart`の位置 |
| macOSの更新のたび | 暗号化していないHLSの検査．`loadSimulatedRequest`の安全なcontext，画面に出さない窓での再生 |
| Safariのメジャーバージョンの更新 | User-Agentの文字列．今はCompassと同じ`Version/26.1`である |
| Spotifyの変更 | 検出できない．ownerが気づいた時に，段階4を繰り返す．止まった時は，設定の切り替えで元の動作に戻せる |
| Previewのたび | ownerのアカウントで1曲．自動にはできない |

Compassの実装は2026-11-30に入り，Chromiumのメジャーバージョンの更新を一度も越えていない．この方式が更新を越えた実績は，Compassにも無い．

## 9. ライセンス

CompassはBSD-3-Clauseで，GPL-3.0のこのrepoで再利用できる．`AGENTS.md`の決まりに従う．

`third_party/compass/`に置く物は，Compassの`LICENSE`（commit 647cb87eのもの）である．Compassに`NOTICE`は無い．

Compassのコードを写す，または元にして書き直すファイルは次のとおりである．各ファイルの先頭に，Compassの著作権の表示（`Copyright 2026 The Compass Authors`）とBSD-3-Clauseである事，元のファイル名，変更の内容を書く．

| Araratのファイル | 元のCompassのファイル |
| --- | --- |
| `ararat_protected_media.mojom` | `media/webkit/public/mojom/webkit_player.mojom` |
| `ararat_protected_media_sites.{h,cc}` | `media/webkit/common/webkit_player_features.{h,cc}` |
| `ararat_protected_media_user_agent.{h,cc}` | `media/webkit/browser/present_as_user_agent.{h,cc}` |
| `ararat_protected_media_host.{h,cc}` | `media/webkit/browser/webkit_player_factory_impl.{h,cc}` |
| `ararat_protected_media_player.{h,cc}` | `media/webkit/browser/webkit_player_impl.{h,cc}` |
| `ararat_protected_media_cdm.{h,cc}` | `media/webkit/browser/webkit_cdm.{h,cc}` |
| `ararat_protected_media_page.{h,mm}`，`.html` | `media/webkit/browser/webkit_player_page.{h,mm}`，`webkit_player.html` |
| `ararat_protected_media_renderer.{h,cc}` | `media/webkit/renderer/webkit_renderer_hooks.{h,cc}`，`safari_page.{h,cc}`，`webkit_cdm_factory.{h,cc}` |
| `ararat_protected_media_url_demuxer.{h,cc}`とその試験 | `media/webkit/renderer/webkit_url_demuxer.{h,cc}`，`webkit_url_demuxer_unittest.cc` |
| `ararat_protected_media_media_renderer.{h,cc}` | `media/webkit/renderer/webkit_renderer.{h,cc}`，`webkit_mse_relay.{h,cc}` |
| `ararat_fairplay_key_system_info.{h,cc}` | `media/webkit/renderer/fairplay_key_system_info.{h,cc}` |
| `ararat_safari_page.js` | `media/webkit/renderer/safari_page.js` |
| `protected-media-skd-init-data.patch`，`protected-media-hls-demuxer-hook.patch` | `patches/media-base-eme_constants.*.patch`，`patches/media-cdm-cdm_type_conversion.cc.patch`，`patches/components-cdm-renderer-external_clear_key_key_system_info.cc.patch`，`patches/third_party-blink-renderer-platform-media-web_content_decryption_module_session_impl.cc.patch`，`patches/media-filters-demuxer_manager.*.patch` |

`ararat_protected_media_data.{h,mm}`と，残りの2つのpatchは新規である．patchは，`engine/patches/README.md`の決まりどおり，先頭の行に再利用した元を書く．

Compassの名前，ロゴ，アイコン，文言は写さない．Compassの検査用のメディア（`media/webkit/test/data/`）は使わず，検査用のHLSは自分で作成する．

## ownerが決める事

| 事 | 選択肢 | 勧め |
| --- | --- | --- |
| 設定の既定値 | 有効，無効 | 段階5が通るまで無効．通った後のPreviewから有効 |
| Safariを名乗る範囲 | `open.spotify.com`だけ，`spotify.com`全部（Compassと同じ） | `open.spotify.com`だけ．段階4でSpotifyが拒否した時に広げるかを改めて決める |
| プライベートウィンドウ | 再生する（非永続），再生せず理由を表示する | 再生する．段階5で端末の上限に達したら，再生しない側に変える |
| プロキシを使うプロファイル | 再生せず理由を表示する，通信がプロキシを通らない事を表示して再生する | 再生せず理由を表示する |
| 拡張機能がメディアの区間の通信を遮断できない事 | 受け入れて設定の説明に書く，この方式を採らない | 受け入れる．対象は許可したホストへの区間の取得だけである |
| 段階4と段階5のアカウント | 普段使いのアカウント，別に用意したアカウント | 別に用意したアカウント．制限が出る可能性がある |
