# 保護されたメディアをAraratのタブの中で再生する設計

2026-12-27時点の設計である．同じ日に反証と再確認を受け，指摘を原本のコードと手元の確認で検証して改訂した．段階0から段階2は実装済みで，実装で変えた所は3.10節にまとめ，該当する節も直した．段階1のレビュー（2026-12-28）の指摘を直し，直さなかった物を7節の「段階1の後に残した事」に書いた．段階3の前半は2026-12-28に終わり，Spotifyが`blob:`のHLSを使う事が分かった（5.4節，7節の「前半の結果」）．

- 読み手は，方式と残る危険を判断するownerと，エンジンとSwiftの両方を実装するworkerである．Chromiumのmedia pipelineとEMEの用語は説明しない．
- ownerは末尾の「ownerが決める事」を決める．workerは7節の順に実装し，各段階の合格条件と止める条件で進退を判断する．
- 主張は次の3点である．Spotifyの音は，CompassのURL playerの経路をAraratの層に書き直して組み込める見込みである．WebKitには通信をさせず，メディアの区間はChromiumが取得してWebKitに渡す．Spotifyが鍵を出すかは，ownerのアカウントで確認するまで確定しないので，その確認を段階3に置く．
- 対象外は，実装，VMP署名の取得，タブの描画ごとWebKitに替える方式，Spotify以外のサイトへの対応，Spotifyの映像（ミュージックビデオなど）である．

この文書は，読んだだけの事と，動かして確認した事を分けて書く．節の中で断りが無い記述は，ソースを読んだ結果である．動かして確認した事は2.1節にまとめる．行数とファイルの数は，Compassについては数えた値，Araratについては目標である（3.2節，3.4節）．

パスの起点は次のとおりである．

| 表記 | 起点 |
| --- | --- |
| `media/webkit/…`，`patches/…`，`docs/design/…`，`ui/external_layer/…` | Compassの写し（commit 647cb87e，BSD-3-Clause，Chromium 159.0.8154.34が元） |
| `media/base/…`，`content/…`，`chrome/…`，`third_party/blink/…`，`services/…` | Chromiumのソース．行番号は，「159:」を付けた物が159.0.8154.112，付けない物が158.0.8127.107のもの |
| `WK….h` | macOS SDKのWebKitの公開ヘッダー |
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
| 11 | ページが`new WebKitMediaKeys`と`createSession`を呼ぶ．Safariの層が`com.apple.fps`のMediaKeysを要求し，browserにCDMができる．CDMは作成の時に`cdm.init`を送り，URLの再生でも再生ページに標準のEMEのMediaKeysを作成する | `safari_page.js:320-330`，`webkit_cdm_factory.cc:101-114`，`webkit_player_factory_impl.cc:196-218`，`webkit_cdm.cc:105-119`，`webkit_player.html:237-250` |
| 12 | `createSession`のデータを鍵の方式と型の名前と一緒に包み，`skd`の要求としてCDMに渡す．再生ページがそれを開き，自分の`<video>`にWebKitの旧式のsessionを作成する | `safari_page.js:240-257`，`:264-271`，`:309`，`webkit_cdm.cc:170-199`，`webkit_player.html:80-97`，`:255-258`，`:327-355` |
| 13 | WebKitが鍵の要求を出し，ページの`webkitkeymessage`まで戻る．ページが自分でライセンスサーバーに送る．この通信はChromiumのネットワークを通るので，Cookieが付き，拡張機能が遮断できる | `webkit_player.html:340-343`，`webkit_cdm.cc:268-279`，`safari_page.js:289-295` |
| 14 | ページが鍵の応答を`update`に渡し，WebKitのsessionに届く．`webkitkeyadded`が戻る | `safari_page.js:214-224`，`webkit_cdm.cc:210-222`，`webkit_player.html:290-292`，`:344-346`，`webkit_cdm.cc:280-298`，`safari_page.js:296-308` |
| 15 | 再生ページが状態を送る．demuxerは，音だけの場合，十分なデータが届くまで初期化を完了しない | `webkit_player.html:485-507`，`webkit_player_impl.cc:209-253`，`webkit_url_demuxer.cc:192-229` |
| 16 | pipelineが，このdemuxerには埋め込み側のrendererが必要と判断し，`WebKitRenderer`を作成する | `patches/media-base-pipeline_impl.cc.patch`，`webkit_url_demuxer.cc:188-190`，`webkit_renderer.cc:41-54` |
| 17 | pipelineが開始位置へのシークと再生速度を指示し，再生ページが`video.play()`を呼ぶ | `webkit_renderer.cc:124-161`，`webkit_player.html:393-409` |
| 18 | 時刻は250 msごとの報告と，その間の外挿でChromiumの要素に反映する．外挿に上限は無い | `webkit_player.html:518`，`webkit_renderer.cc:169-176`，`:218-223` |
| 19 | 音が出ている間，タブを音が出ている状態にする | `webkit_player.html:502`，`webkit_player_impl.cc:157-165`，`:127-134` |

ステップ9から14の鍵の交換と，ステップ15の状態の報告は，どちらが先でも成り立つ作りである．Compassの記録では，Spotifyの曲は先頭の10秒が暗号化されていない（`docs/design/webkit-player.md:540-543`）．ステップ14の鍵が使える状態（usable）は，旧式の`webkitkeyadded`から作成する値であり，音が出ている証拠にはならない．

### 1.3 再生中の操作と異常

| 操作 | 動き | 場所 |
| --- | --- | --- |
| 一時停止 | 要素の一時停止がpipelineの速度0になり，再生ページが`video.pause()`を呼ぶ | `webkit_renderer.cc:151-161`，`webkit_player.html:393-395` |
| シーク | `Flush`で止め，`StartPlayingFrom`で再生ページの`currentTime`を設定する．`seeked`の返事で再開する．demuxer側のシークは何もしない | `webkit_renderer.cc:108-149`，`webkit_url_demuxer.cc:132-136`，`webkit_player.html:401-409`，`:436-466`，`webkit_player_impl.cc:262-269` |
| 曲送り | ページが新しい`src`を設定する．新しいプレイヤーが同じ再生ページを引き継ぎ，`reset`で`<video>`を空にしてから`load`する．`reset`が消すのは，CDMごとの鍵のオブジェクトと要素への関連付けだけで，sessionの表（`sessions`，`legacySessions`）は残る．再生ページからの通知（`state`，`seeked`，`ended`，`error`）は，どの読み込みが出した物でも，その時点のプレイヤーに渡る．シークの番号はプレイヤーごとに0から始まる | `webkit_player_impl.cc:76-81`，`webkit_player.html:379-390`，`:31-40`，`:56-65`，`:213-218`，`webkit_player_page.mm:416-428`，`webkit_player_impl.cc:262-269`，`:365-372` |
| 曲の終わり | `ended`がpipelineの終了になる | `webkit_player.html:514`，`webkit_renderer.cc:256-266` |
| 音量と要素の消音 | 要素の音量が再生ページの`video.volume`になる．要素の消音は音量0として届く | `webkit_renderer.cc:163-167`，`webkit_player.html:411-413` |
| タブの消音 | タブの消音の変化を再生ページの`video.muted`に反映する．プレイヤーの作成時にも反映する | `webkit_player_impl.cc:86-91`，`webkit_player.html:414-417` |
| タブを閉じる，ページを離れる | 文書と一緒にCDMとプレイヤーが破棄され，参照が無くなった再生ページがWKWebViewを外す | `webkit_player_factory_impl.cc:69-101`，`:134-140`，`webkit_cdm.cc:121-129`，`webkit_player_page.mm:295-305` |
| back/forward cache | 文書が残る間，再生ページも残る．pipelineは一時停止でrendererを破棄し，その時に速度を0にする | `docs/design/webkit-player.md:444-445`，`webkit_renderer.cc:32-39` |
| rendererのクラッシュ | Mojoの切断でプレイヤーは破棄される．文書に付けたデータ（再生ページとCDMの表）は，Chromiumの決まりで，クラッシュの後の次のnavigationまで残る | `webkit_player_factory_impl.cc:220-227`，`content/public/browser/document_user_data.h` 159:52-58 |
| WebKitのweb content processの終了 | 再生ページを使えない状態にする．要素のエラーは，初期化中なら`DEMUXER_ERROR_COULD_NOT_OPEN`，rendererが引き継いだ後なら`PIPELINE_ERROR_DECODE`である．CDMの要求は失敗し，sessionは閉じる．CDMは終了した再生ページを持ち続けるので，同じMediaKeysでの要求は失敗し続ける．新しい再生ページは，新しいCDMかプレイヤーの作成で作成される | `webkit_player_page.mm:232-236`，`:402-414`，`webkit_player_impl.cc:199-202`，`webkit_url_demuxer.cc:252-256`，`webkit_renderer.cc:268-270`，`webkit_cdm.cc:137-143`，`:308-325`，`webkit_player_factory_impl.cc:79-85` |
| スリープ | 専用の処理は無い | `media/webkit/`にスリープと電源の処理は無い |
| ログインのページ | 一覧は`spotify.com`とその下のホスト全部なので，`accounts.spotify.com`もSafariを名乗る | `media/webkit/common/webkit_player_features.cc:30-60`，`:73-86` |

Compassの回復の試験（`webkit_player_browsertest.cc:315-331`）は，暗号化していないHLSを新しく読み込み直す検査である．既存のMediaKeysのまま再生ボタンを押して回復する事は，Compassでも確認されていない．

設計書と実装が食い違う所が4つある．Araratの設計は実装の側を前提にする．

- 設計書は，クラッシュが2回続いたらFairPlayを止めてWidevineに戻すと書く（`docs/design/webkit-player.md:283-286`）．実装は，毎回新しい再生ページを作成する．Widevineはステップ2で外してあるので，戻る先も無い．
- 設計書は，再生ページの通信をcontent rule listで全部遮断すると書く（`:269-270`）．実装にその処理は無い．navigationを止める処理だけがある（`webkit_player_page.mm:239-246`）．
- 設計書は，再生ページを`loadSimulatedRequest`でhttpsのoriginに読み込むと書く（`:267-269`）．実装は独自のschemeで読み込み，非公開の`_registerURLSchemeAsSecure:`で安全なcontextにする（`webkit_player_page.mm:330-341`，`:366-370`）．
- 設計書は，非公開のAPIとして`_setWindowOcclusionDetectionEnabled:`と`_setLegacyEncryptedMediaAPIEnabled:`を挙げ，1つでも無ければFairPlayを止めると書く（`:385-389`）．実装は`_setLegacyEncryptedMediaAPIEnabled:`を呼ばない．`_registerURLSchemeAsSecure:`が無くても記録を出して進む（`webkit_player_page.mm:336-341`）．再生ページの作成に失敗するのは，Remote Layer APIが使えない時，`_setWindowOcclusionDetectionEnabled:`が無い時，`CAContext`を作成できない時の3つである（`:307-310`，`:354-358`，`:361-365`）．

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

### 2.1 動かして確認した事（2026-12-27と28）

どの確認も，サイトに接続せず，アカウントを使わず，窓を画面に出さずに行った．確認用の実行ファイルはad-hoc署名のコマンドラインの実行ファイルで，MacのOSはmacOS 27.2.1である．再生ページは`loadSimulatedRequest`で`https://player.ararat.invalid/`に読み込み，data storeは非永続にした．

1. WKWebViewの単体の確認．無音のWAVを`<video>`で再生した．

   | 条件 | 安全なcontext | `com.apple.fps`のMediaKeys | 6秒後の`currentTime` | 250 msのtimerの回数 |
   | --- | --- | --- | --- | --- |
   | 窓に入れない | はい | 作成できた | `play()`が完了しない | 計測できない |
   | 画面に出さない窓に入れる | はい | 作成できた | 5.82秒 | 10 |
   | 画面の外の窓を`orderFrontRegardless`で出す | はい | 作成できた | 5.82秒 | 11 |
   | 上に加えて`_setWindowOcclusionDetectionEnabled:NO` | はい | 作成できた | 5.82秒 | 24 |

   この結果から分かるのは次の3点である．
   - 公開のAPIの`loadSimulatedRequest`だけで安全なcontextになる．
   - 6秒の再生には窓が必要だが，画面に出す必要は無かった．非公開の`_setWindowOcclusionDetectionEnabled:`が無い場合，ページは非表示の扱いになり，250 msのtimerが約0.6秒の間隔に落ちる．
   - `WebKitMediaKeys`，`ManagedMediaSource`，`com.apple.fps`と`com.apple.fps.1_0`（初期化データは`cenc`，`sinf`，`skd`）は，entitlementの無いprocessのWKWebViewに，設定を変えなくても存在する．Widevineは無い．

   6秒の結果であり，長時間の再生，App Nap，画面のロック，スリープは確認していない（4.2節）．
2. メディアの区間の取得経路の確認．無音のAACを，バイト範囲を指定するfMP4のHLS（24秒，区間7個）にし，プレイリストを`data:`のURLで`<video>`に設定した．区間のURLが指す先を変え，同じprocessの中のループバックのHTTPサーバーに届いた要求と，8秒後の`currentTime`を記録した．

   | 条件 | 区間の要求が届いた先 | 8秒後の`currentTime` |
   | --- | --- | --- |
   | 区間はループバックのHTTP | サーバーに7個のバイト範囲の要求が届いた | 7.58秒 |
   | 上に加えて，`^https?://`を遮断するcontent rule list | どこにも届かない（0件） | 0秒 |
   | 区間は独自のscheme（`WKURLSchemeHandler`を登録） | handlerに7個のバイト範囲の要求が届いた | 7.63秒 |
   | 独自のschemeと，上のcontent rule listの併用 | handlerに7個 | 7.63秒 |
   | 区間は解決できないホスト名．data storeの`proxyConfigurations`を同じサーバーに向ける | サーバーに`CONNECT ホスト名:443`が届いた．区間のURLがhttpの時も，httpsの時も，443番への`CONNECT`であった | 0秒（TLSを終端していないため） |
   | 区間の応答を302にする（別のホスト名，同じホスト名の両方） | 最初の要求だけが届き，転送先への要求は届かなかった | 0秒 |
   | プレイリストに`skd:`の鍵のタグを加える（区間はHTTP，独自のschemeの両方） | `webkitneedkey`が`skd://…`の初期化データで発火し，`WebKitMediaKeys`の旧式のsessionを作成できた．偽の証明書なので`webkitkeyerror`になった | 0秒（鍵を待つ） |

   この結果から分かるのは次の4点である．
   - WebKitによるHLSの区間の取得は，content rule listで遮断でき，data storeのプロキシの設定に従う．navigationの通知（`decidePolicyForNavigationAction`）には，区間の取得は現れなかった．
   - 区間のURLを独自のschemeにすると，WebKitはネットワークに接続せず，アプリのhandlerから区間を受け取って再生する．暗号化していないHLSでの結果である．
   - `skd`の鍵の要求は，区間の渡し方に関係なく，旧式のAPIに届く．`_setLegacyEncryptedMediaAPIEnabled:`は不要であった．
   - この構成では，WebKitは区間の302の転送先に要求を出さなかった．転送を追わない原因は調べていないので，一般の性質としては扱わない．

   再確認の後に，区間を独自のschemeで渡す形だけを，条件を変えて確認した．

   | 条件 | 結果 |
   | --- | --- |
   | 全部の区間が同じURL（上の表の形） | WebKitは，隣り合う初期化の区間と最初の区間を，1つの要求（`bytes=0-2671`）にまとめた |
   | 区間ごとに別のURL．範囲のタグは無い | 区間ごとに，`Range: bytes=0-`の要求が届いた．8秒後の`currentTime`は7.66秒 |
   | 応答を3秒ずつ遅らせる | WebKitは取り消さずに待ち，届いた後に再生が進んだ |
   | 同時に待つ2つの要求に，逆の順で応える | 再生が進んだ．その後の要求は1つずつ届いた |
   | 応答の前に`src`を外す．応答の前にシークする | 待っている要求ごとに`stopURLSchemeTask:`が呼ばれた．その要求に何も返さなければ，次の読み込みは再生できた．24秒の音の先頭から20秒へのシークでは，取得済みの区間を含めて，間の区間が順に全部要求された |
   | 取り消された要求に`didFailWithError:`を返す | 例外（`NSInternalInconsistencyException`，This task has already been stopped）でprocessが終了した |
   | `skd`の鍵の要求に，鍵のURI，ID，偽の証明書を並べたデータで旧式のsessionを作成する | URIが要求と同じ時は，証明書のエラー（code 6）になった．URIが違う時と，同じURIの2個目は，code 1になった．どの場合も，`<video>`は`error`にならず，待ち続けた |

   2026-12-28に，段階2の実装の前に，同じ形（画面に出さない窓，独自のschemeの区間，無音のAAC）で，音を消す方法と，長く動かした時の動作を確認した．

   | 条件 | 結果 |
   | --- | --- |
   | `muted`を真にする，または`volume`を0にして再生する | `playing`は出るが，`currentTime`は0のまま進まない．既定の設定では，ページのtimerも止まる |
   | 再生中に`muted`を真にする | 時刻は進むが，約10秒後にページのscriptが止まり，`timeupdate`が届かなくなる |
   | `volume`を1e-9にする | 時刻が進み，`timeupdate`も約0.25秒ごとに届く |
   | 一時停止のまま待つ | 既定の設定では，約10秒後にページのscriptが止まる．`WKPreferences.inactiveSchedulingPolicy`を`WKInactiveSchedulingPolicyNone`にすると止まらない |
   | `WKInactiveSchedulingPolicyNone`にして，窓に入れない | 読み込みが始まらない．窓は必要である |
   | 区間の要求に`didFailWithError:`を返す | 初期化の区間では`<video>`が`error`になる．後の区間では，`stalled`と`waiting`が出るだけで，`error`にならない |
   | `volume`を1e-9にし，605秒再生する | 605秒まで進み，`timeupdate`の間隔は最大0.32秒だった |
3. Compassの配布版（20261224.0134の`.dmg`，起動していない）の署名．Developer ID Applicationで署名し，hardened runtimeが有効で，公証のticketが付いている．entitlementsは，アプリの識別子，カメラやマイクなどの機器，`keychain-access-groups`だけで，FairPlayやWebKitに関する物は無い．frameworkの実行ファイルには`compass-webkit-player`，`_setWindowOcclusionDetectionEnabled:`，`_registerURLSchemeAsSecure:`の文字列がある．元のChromiumは159.0.8154.113である．
4. Compassのpatchの適用．WebKitでの再生に関係する43個を，変更の無いChromium 159.0.8154.112の該当ファイルに`git apply --check`で確認した．41個が適用でき，適用できないのは`toast_id.cc`と`toast_id.h`の2個である．この2個は通知の表示用で，Araratは使わない．音の経路の21個は，158.0.8127.107と159.0.8154.112の作業中のソースの両方で，21個とも適用できた．
5. CompassのGitHub．issue 67件とpull request 27件に，DRM，Spotify，Netflix，WebKitの再生についての報告は無い．
6. WebKitのdata storeの削除（`removeDataStoreForIdentifier:`）の確認は，できなかった．ホームディレクトリを作業用のディレクトリに向けた確認用の実行ファイルが，識別子の一覧の取得より前に異常終了した．原因は調べていない．削除の設計（3.7節）は，この結果に依存しない形にした．

1と2は暗号化していない音での結果である．FairPlayの鍵の取得と復号は確認していない．3は，Developer IDとhardened runtimeの組み合わせで出荷されている事実を示すが，その配布版でFairPlayが動く事を確認したものではない．

Compassの側の確認として，2026-12-01の手での確認の記録がある（`docs/design/webkit-player.md:314-347`，`:540-543`，commit 5e4182ce）．Spotify自身が作成した`data:`のHLSプレイリスト，fMP4のバイト範囲，SAMPLE-AES，`skd`，文書に入らない`<video>`，暗号化されていない先頭10秒を超える再生，シーク，次の曲への移行である．Compassの自動の試験（`webkit_player_browsertest.cc:221-242`）は，6秒の暗号化していないHLSの検査で，Spotifyの再生を保証する物ではない．

### 2.2 読んでも確認できない事

| 事 | 確認する最短の方法 | 成り立たなかった時の影響 |
| --- | --- | --- |
| Spotifyが今もSafari向けにHLS（`data:`か`blob:`）と旧式のEMEを使い，FairPlayの鍵を出す | 7節の段階3．ownerのアカウントで1曲を30秒再生する | この方式は成り立たない．止める |
| Araratの署名（Developer ID，hardened runtime）でFairPlayの鍵が取得できる | 同じ段階3．Compassの配布版が同じ種類の署名で出荷されているので，成り立つ見込みである | 止める |
| 独自のschemeで渡した区間を，WebKitがFairPlayで復号して再生する | 同じ段階3．鍵が届いた後に10秒を超えて音が続くかで分かる | 4.1節の代わりの手段（data storeのプロキシ）に替える |
| 非永続のdata storeでFairPlayの鍵が取得できる | 同じ段階3 | 段階4（永続のdata storeと消し方）を先に実装してから，段階3を再実行する |
| Spotifyのアカウントに，追加の確認や制限が出ない | 段階3と段階6．この確認のために用意したアカウントで行う | 止める．同じアカウントで再試行しない |
| `createSession`のデータが，鍵の要求の初期化データで始まるか．プレイリストの形とCDNのホスト名は，前半で分かった（7節の「前半の結果」） | 段階3の後半．`session`の行の`starts-with-request=`で分かる | 3.6節の決まり8の照合を作り直す |
| SpotifyのCDNが，区間の応答に，`open.spotify.com`へのCORSの許可を付ける | 段階3の後半．区間の取得の結果の番号で分かる | 再生できない．CORSを使わない取得に替えるかを，別のレビューで決める |
| Spotifyが，同時に2つの要素で読み込む（次の曲の先読み） | 段階3の後半．曲が鳴っている間に，次のHLSが要素に設定されたかを記録する（`source`の行の`while-playing`） | 3.6節の「最後に読み込んだ物が再生する」決まりでは，再生中の曲が止まる．要素ごとに`<video>`を持つ形に替える |
| 窓を画面に出さない構成で，HLSとFairPlayの音が長時間続く | 段階2で暗号化していないHLSを10分，段階6でSpotifyを1時間再生する | 画面の外に出す構成，さらに`_setWindowOcclusionDetectionEnabled:`を使う構成に戻す．どちらもCompassが両方を使っている構成である |
| FairPlayの端末の識別が，WebKitのdata storeのディレクトリの中に入る | 段階4．Spotifyを再生した後のdata storeを削除し，次の再生で新しい端末として扱われるかを見る | data storeの削除では消えない．消せない物が残る事を設定の説明に書くか，この方式を止める |
| `removeDataStoreForIdentifier:`が，使用中，未作成，削除済みの識別子に返す結果 | 段階4の最初に，Araratのアプリの中で確認する | 3.7節は，エラーの後に識別子の一覧で不在を確認する形なので，一覧が取得できれば成り立つ．一覧も取得できなければ止める |
| WebKitがmacOSのNow Playingに自分を登録し，メディアキーがWebKitに直接届く | 登録する事は，段階2の検査の間のWebKitの記録で確認した．メディアキーでの動きは，段階3の後半と段階6で，再生中にメディアキーとコントロールセンターを操作して確認する．段階2のbrowser testでは，ownerのMacのほかのアプリの再生に影響するので，操作していない | ページの表示と音が食い違う．3.8節の同期は段階2で入れた |
| スリープからの復帰後に，要素の状態と音が一致する | 段階6．再生中に1分スリープさせる | 同じく3.8節の同期を加える |
| SpotifyのページがHLSとMSEのどちらを選ぶかの条件．`blob:`のURLの中身は，前半でHLSのプレイリストだと分かった（5.4節） | 条件は，接続しても記録からは分からない | HLSで再生できる間は，影響は無い |
| Spotifyが`ManagedMediaSource`，`navigator.vendor`，`window.chrome`を見るか | 段階7．5.2節の「不明」の項目を1つずつ外して再生する | 外せない項目はSafariの層に残す |
| Chromiumのrendererの選択を，patchなしの条件付きfactoryに替えられる | 段階1．呼び出しの順は3.4節のとおり成り立つ．動作は偽の再生ページで分かる | Compassと同じpatch 3個に戻す |
| ログイン，Service Worker，設定を有効にする前のキャッシュがある状態で，Spotifyのページが再生の経路を選ぶ | 段階3．空のデータのディレクトリで行う．設定を無効にしてSpotifyを一度使った後の状態と，普段のプロファイルでは，段階6まで行わない | 5.1節に，サイトデータの消去を案内する文を加える |
| 各サービスの利用規約が，Safariを名乗る再生を認めるか | 規約の本文をownerが読む | ownerの判断になる |

## 3. Araratの設計（音だけ）

### 3.1 方針

Compassのうち，Spotifyが実際に通る経路だけを持つ．MSEの中継，映像の穴，Widevineの失敗の検出と自動の切り替え，サイトごとの切り替え，Edgeを名乗る処理は持たない．

書き直す範囲は，次の基準で決める．

- Spotifyのページから見える動作（User-Agent，Safariの層が定義する物，鍵の方式，イベントの種類と順）は，Compassが2026-12-01に手で確認した構成から，理由がある所だけを変える．変える所は5.2節の表に理由を書き，アカウントを使う段階で確認する．
- Chromiumの内部と，browserとWebKitの間だけで決まる動作は，Araratの決まりに合わせて書き直し，patchを減らす．減らした所には，Compassの形に戻す手順を書く．
- WebKitにはネットワークへの接続をさせない（4.1節）．
- 一覧に無い文書の動作を変えない．判定は，browserが，文書のoriginと設定で行う（5.1節）．

### 3.2 加えるファイル

`engine/ararat/`に，既存の命名（`ararat_*.{cc,mm,h}`）で置く．行数は目標であり，数えた値ではない．比較の基準として，Compassの`media/webkit/browser/`と`media/webkit/renderer/`は，試験，MSE，Edge，Widevineの検出を含めて7,533行である．

| ファイル | 役割 | 元にするCompassのファイル | 目標 |
| --- | --- | --- | --- |
| `ararat_protected_media.mojom` | rendererとbrowserの間のinterface．URLの読み込み，再生の操作，状態，鍵の要求の通知，CDMの作成 | `media/webkit/public/mojom/webkit_player.mojom` | 90行 |
| `ararat_protected_media_sites.{h,cc}` | 対象の文書の判定，SafariのUser-Agent，許可するメディアのホスト | `media/webkit/common/webkit_player_features.{h,cc}` | 120行 |
| `ararat_protected_media_playlist.{h,cc}` | プレイリストの検査と再構成（4.1節） | 新規 | 220行 |
| `ararat_protected_media_user_agent.{h,cc}` | WebContentsごとの観察者と，転送を止めるthrottle．navigationごとにUser-Agentの上書きを付け外しし，上書きを付けてcommitした文書に，文書の状態を作成する．復元する履歴から，上書きの印を外す（5.1節） | `media/webkit/browser/present_as_user_agent.{h,cc}` | 110行 |
| `ararat_protected_media_host.{h,cc}` | frameごとのMojoの窓口と，文書ごとの状態（再生ページ，プレイヤー，読み込みの世代，CDMの表）．文書，設定，プロファイルを検査し，鍵の要求に番号を付ける | `media/webkit/browser/webkit_player_factory_impl.{h,cc}` | 300行 |
| `ararat_protected_media_player.{h,cc}` | プレイヤー1つ．読み込み，速度，シーク，音量，タブの消音，音が出ている状態，区間の取得 | `media/webkit/browser/webkit_player_impl.{h,cc}` | 340行 |
| `ararat_protected_media_cdm.{h,cc}` | `media.mojom.ContentDecryptionModule`の実装．sessionの所属と世代，大きさと数の上限 | `media/webkit/browser/webkit_cdm.{h,cc}` | 400行 |
| `ararat_protected_media_page.{h,mm}` | 再生ページのinterface（ヘッダー．段階1で作成した）と，その本物．非表示の窓，WKWebView，メッセージの往復，scheme handler，content rule list，WebKitのprocessの終了の検出 | `media/webkit/browser/webkit_player_page.{h,mm}` | 380行 |
| `ararat_protected_media_page.inc` | 再生ページのHTMLとJavaScript．C++の文字列として読み込む．読み込みごとの`<video>`と旧式の鍵のsessionだけを持つ | `media/webkit/browser/webkit_player.html` | 240行 |
| `ararat_protected_media_store.{h,mm}` | プロファイルごとのWebKitのdata storeと，その所有の記録．作成，削除待ち，削除（3.7節） | 新規 | 260行 |
| `ararat_protected_media_renderer.{h,cc}` | renderer processの側の登録．文書の判定の問い合わせ，Safariの層の実行，鍵の方式の差し替え（`com.apple.fps`の定義を含む．受け付ける問い合わせはCompassと同じ），記録の時だけのページの観察，rendererとdemuxerとCDMのfactoryの登録，HLSのBlobの読み取り | `media/webkit/renderer/webkit_renderer_hooks.{h,cc}`，`safari_page.{h,cc}`，`webkit_cdm_factory.{h,cc}`，`fairplay_key_system_info.{h,cc}` | 380行 |
| `ararat_protected_media_demuxer.{h,cc}` | 読まないdemuxer．メタデータが届くまで初期化を待つ．browserへの接続を持ち，エラーをpipelineに報告する | `media/webkit/renderer/webkit_url_demuxer.{h,cc}`，`webkit_mse_relay.{h,cc}`の`Connection` | 300行 |
| `ararat_protected_media_audio_renderer.{h,cc}` | `media::Renderer`．時刻の外挿（上限あり），シーク，buffering state | `media/webkit/renderer/webkit_renderer.{h,cc}` | 300行 |
| `ararat_safari_page.inc` | Safariの層．5.2節の表のとおり．既存の`ararat_translation_script.inc`と同じく，C++の文字列として読み込む | `media/webkit/renderer/safari_page.js` | 420行 |
| `ararat_safari_record.inc` | 記録の引数を付けた起動でだけ，Safariの層の後に実行する．ページが呼ぶ再生と鍵のAPIを観察し，7節の「記録に入る物」の行にする | 無し（新しく書く） | 130行 |

段階2までに作成した物（表のうち`_store`のほかの全部）は，数えると3,709行，試験は3,979行である．段階1の後は2,735行と2,577行だった．ほかに，起動の引数の機能の指定を1つにまとめる`ararat_enabled_features.{h,cc}`を加えた（7節の「既定で無効」）．段階4の`_store`は，所有の記録を読み戻す間の再生と削除の順序を制御し，記録の破損にも対処するため，目標の260行を超えた．VM専用の検査は`ararat_protected_media_store_check.mm`に分けた．

### 3.3 Compassから写す物，書き直す物，捨てる物

| Compassの物 | 扱い | 理由 |
| --- | --- | --- |
| `safari_page.js`の旧式のEMEの部分 | 写して，5.2節の行を直す | Spotifyのページから見える動作を保ち，`skd`の鍵の要求だけで動かすため |
| `webkit_url_demuxer.*` | 写して削る | 音だけなので，映像のstreamと音声トラックの選択を外す |
| `webkit_cdm.*` | 書き直す | `cdm.init`と証明書の設定を外す．sessionの所属と世代の確認，上限，記録の制限を加える（3.6節，4.4節，4.5節） |
| `fairplay_key_system_info.*` | 写して削る | AC-3とE-AC-3を外す．受け付ける初期化データの種類（`cenc`，`sinf`，`skd`）とコーデックは，5.3節の理由で同じにする |
| `webkit_player.html` | 書き直す | MSEの操作，標準のEMEのsession，バイト列の取得を外す．`<video>`を読み込みごとに作成する（3.6節） |
| `webkit_player_page.mm` | 書き直す | 独自のschemeでのページの読み込み，`_registerURLSchemeAsSecure:`，`CAContext`を外す．区間のscheme handlerとcontent rule listを加える（4.1節） |
| `webkit_player_impl.*`，`webkit_player_factory_impl.*` | 書き直す | MSEの操作，GPUへの登録，開発用の全MSEの経路を外す．検査，世代，区間の取得を加える |
| `webkit_renderer.*` | 書き直す | 穴のframe，frameの数，CDMのidの登録を外す．時刻の外挿に上限を付ける |
| `webkit_mse_relay.*` | 接続の部分だけ書き直す | `ChunkDemuxer`の観察者と保存は映像用である |
| `present_as_user_agent.*` | 書き直す | Edgeを外す．付ける場所をタブからWebContents全部に変える（3.5節）．一覧の外への転送を扱う（5.1節） |
| `webkit_renderer_hooks.*`，`safari_page.cc`，`webkit_cdm_factory.*` | 書き直す | Araratのhookの決まりに合わせる．WidevineWatch，PlayReady，process全体に効く`AudioVideoTracks`の有効化を外す |
| `widevine_watch.*`，`protected_video_host.*` | 捨てる | Widevineが失敗したサイトを自動で一覧に加える機能は入れない |
| `webkit_player_pref.*`，サイト情報の行，設定の画面，通知のpill | 捨てる | 一覧は固定である．画面はSwiftで作成する |
| `edge_page.js`，`present_as_edge`の試験 | 捨てる | Windows用である |
| `ui/external_layer/`，vizなどのpatch | 今は持たない | 映像用である（6節） |

### 3.4 Chromiumのpatch

段階3までの4つのpatchに，段階4で消去と保存のためのpatchを1つ加える．

| patch | 触るファイル | 目的 | 追加の目標 | 159での適用 |
| --- | --- | --- | --- | --- |
| `protected-media-skd-init-data.patch` | `media/base/eme_constants.{h,cc}`，`media/cdm/cdm_type_conversion.cc`，`components/cdm/renderer/external_clear_key_key_system_info.cc`，`third_party/blink/renderer/platform/media/web_content_decryption_module_session_impl.cc`，`third_party/blink/renderer/modules/encryptedmedia/media_key_session.cc` | 初期化データの種類に`skd`と`sinf`を加える．`skd`は，ページに届く`encrypted`イベントの種類を，Compassと同じ`skd`にするためである．ページが渡す文字列の`skd`は，`generateRequest`で，hookが受け入れた時だけ認識する（5.1節）．`sinf`は，`com.apple.fps`についての問い合わせに答えるための名前だけで，`generateRequest`では，どの文書でも拒否する | 29行 | Compassの5個は適用できた．158と159でファイルは一致する．`media_key_session.cc`はCompassが触らないファイルで，Araratのhunkを159で書いた |
| `protected-media-hls-demuxer-hook.patch` | `media/filters/demuxer_manager.{h,cc}`，Blinkの`platform/media/web_media_player_impl.{h,cc}`，`platform/media/media_player_client.h`，`core/html/media/html_media_element.{h,cc}` | Chromium自身のHLS demuxerの前に，埋め込み側のdemuxerを試す．Blobを読むためにChromiumのHLS demuxerの読み取り機能を渡す．交替を前の要素に通知するコールバックも渡す | 当初37行，交替通知を含めて77行 | Compassの2個は158と159でファイルが一致する．交替通知を含む7ファイルで159への適用を確認した |
| `protected-media-renderer-hooks.patch` | `content/renderer/media/media_factory.cc`，`chrome/renderer/chrome_content_renderer_client.cc`，`chrome/renderer/BUILD.gn`，`media/mojo/clients/BUILD.gn` | rendererとCDMのfactoryを差し込むhook，鍵の方式の差し替え，Safariの層の実行 | 26行 | Compassの4個は適用できた．Araratのhunkは書き直すので，実装の時に確認する |
| `protected-media-browser-hooks.patch` | `chrome/browser/chrome_browser_interface_binders.cc`，`chrome/browser/universal_web_contents_observers.cc` | frameのMojoの窓口の登録，WebContentsの作成の通知 | 12行 | 1個目はCompassのpatchが適用できた．2個目はCompassが触らないファイルである |
| `protected-media-store.patch` | `chrome/browser/browsing_data/chrome_browsing_data_remover_delegate.cc`，`chrome/browser/profiles/profiles_state.cc` | メディアのライセンスの消去への参加，所有の記録のLocal Stateへの登録 | 13行 | 段階4で追加 |

数は次のように分ける．

| 数 | 値 | 確かさ |
| --- | --- | --- |
| Compassが同じ経路のために変更するChromiumのファイル | 21個 | 数えた |
| その追加の行 | 空白行を除いて289行，空白行を含めて314行．削除は2行 | 数えた．`git apply --numstat`の値は314と2である |
| Araratが触るファイル | 段階2の14個に段階4で2個，交替通知でBlinkの5個を加え，21個 | 段階4で目標の15個を超えた1個は，プロファイルの削除の記録を登録している`profiles_state.cc`である．同じ場所に所有の記録を登録する1行を加えた |
| Araratの追加の行 | 段階2の110行に段階4で13行，交替通知で40行を加え，163行（削除は4行） | `git apply --numstat`で数える |
| 段階4で下の「戻し方」を全部使った時のファイル | 20個 | 交替通知を追加する前の見積もり |

当初の設計でCompassの21個から外した9個を次の表に示す．このうち`web_media_player_impl.cc`は交替通知のために変更する．MediaKeysの取り外しの処理は変えない．

| 外すファイル | 数 | 外せる条件と，戻し方 |
| --- | --- | --- |
| `media/base/demuxer.{h,cc}`，`media/base/pipeline_impl.cc` | 3 | rendererの選択を，Chromiumに既にある条件付きのfactory（`RendererFactorySelector::AddConditionalFactory`）で行う．成り立つ条件は下に書く．成り立たなければ，Compassの3個（空白行を除いて14行）に戻す |
| `media/base/cdm_context.{h,cc}` | 2 | pipelineはCDMを見てrendererを選ばない．FairPlayのCDMの識別は，Araratのrendererの側のCDMのfactoryが作成したCDMのidを覚える形にする |
| `third_party/blink/renderer/platform/media/web_media_player_impl.cc` | 1 | Chromiumの要素にFairPlayのMediaKeysを関連付けない（3.6節の決まり7）．関連付けが必要と分かった時は，このpatchの取り外しの部分（9行）と`cdm_context`の2個を戻す |
| `content/renderer/BUILD.gn` | 1 | `media_factory.cc`は関数ポインタのhookを定義するだけで，Araratのヘッダーを読まない |
| `chrome/browser/ui/tabs/BUILD.gn`，`tab_features.cc` | 2 | User-Agentの観察者を，全WebContentsが通る`AttachUniversalWebContentsObservers`で付ける（3.5節） |

加える3個は，`chrome/browser/universal_web_contents_observers.cc`，`third_party/blink/renderer/modules/encryptedmedia/media_key_session.cc`（3.10節の`skd`の行），段階4の`chrome/browser/browsing_data/chrome_browsing_data_remover_delegate.cc`である．最後の物のhookは関数ポインタをそのファイルに定義するので，`chrome/browser/browsing_data/BUILD.gn`は触らない見込みである．Swiftから呼ぶ関数を加える時は，Araratの既存の`link-ararat-layer.patch`の`chrome/app/framework.order`に名前を加える．

条件付きのfactoryが成り立つ条件は，Chromiumの呼び出しの順から次のとおりである（158と159で同じ）．

| 順 | 処理 | 場所（159） |
| --- | --- | --- |
| 1 | プレイヤーごとにfactory selectorを作成する | `content/renderer/media/media_factory.cc:431-435`，`:538-559` |
| 2 | FFmpegがHLSを検出し，pipelineを止めてHLS用に再起動する | `media/filters/ffmpeg_demuxer.cc:1291`，`media/filters/demuxer_manager.cc:100-132` |
| 3 | demuxerを作成し，同期で`OnDemuxerCreated`を呼んでpipelineを開始する | `third_party/blink/renderer/platform/media/web_media_player_impl.cc:3055-3069`，`:3085-3089` |
| 4 | pipelineがrendererを作成する時に，selectorが条件を評価する | `web_media_player_impl.cc:3011-3040`，`media/base/renderer_factory_selector.cc:53-70` |

- プレイヤーごとに，URL用のdemuxerを使うかを表すフラグを持つ．フラグは，URL用のdemuxerの作成に成功した時に真にする．demuxerの`Initialize`で立てると，順4に間に合わない場合がある．
- フラグは，最初のFFmpegの経路では偽である．
- 条件は何度評価しても同じ結果を返す．rendererの種類の取得とfactoryの取得で2回評価される．
- フラグは`Resume`でも保つ．新しい読み込みと，demuxerの作成の失敗で偽に戻す．別のプレイヤーに引き継がない．
- Compassは，「次に作成する`DemuxerManager`」のためのfactoryを静的な変数に置く（`patches/media-filters-demuxer_manager.cc.patch`）．`media_factory.cc:451-455`には，途中でプレイヤーの作成を止める分岐がある．Araratは，同じ関数の中で消費されなかった受け渡しを，関数を出る時に消す．

Araratの既存のpatchと同じファイルを触るのは，`chrome_browser_interface_binders.cc`（`disable-ai.patch`）と`chrome/renderer/BUILD.gn`（`disable-ai.patch`，`browser-tests-disabled-features.patch`）である．hunkの位置は重ならない見込みだが，159への更新の後の系列で確認する．

hookは，Araratの決まり（`engine/ararat/ararat_hooks.h`）どおり，Chromiumのファイルに`g_ararat_*`の関数ポインタを定義する．例外はrendererである．renderer processには，Araratのコードを呼ぶ箇所がまだ無いので，`chrome_content_renderer_client.cc`からAraratの関数を直接呼び，その中で`media_factory.cc`と`demuxer_manager.cc`の関数ポインタを設定する．

### 3.5 Araratの各部との接続

| 接続先 | 設計 | 確認の状態 |
| --- | --- | --- |
| 窓のホスト | 再生ページは，browser processで1枚だけの，画面に出さない窓に置く．`ARWindowHost`は管理しない．`isVisible`が偽なので，表示中の窓を数える既存の処理（`macos/Sources/Ararat/main.swift:5018`など）には入らない | 画面に出さない窓での10分の再生を，単体の実行ファイルとbrowser testで確認した（2.1節，7節の「段階2の結果」）．署名したAraratの中では未確認 |
| タブ | 文書ごとに再生ページを1つ持つ．窓の間の移動ではWebContentsが変わらないので，再生は続く．タブの破棄と読み込み直しでは文書と一緒に破棄される | 読んだだけ |
| 戻る，進む | 再生ページかCDMを作成した文書は，back/forward cacheに入れない（`content::BackForwardCache::DisableForRenderFrameHost`．`content/public/browser/back_forward_cache.h` 159:198）．ページを離れると文書と再生ページが破棄され，戻るとSpotifyのページが読み込み直される | 読んだだけ |
| Peek | PeekのWebContentsはタブではない（`engine/ararat/ararat_window_host.mm:1764`，`:2016`）．User-Agentの観察者を`AttachUniversalWebContentsObservers`で付けるので，Peekにも付く（`chrome/browser/chrome_content_browser_client.cc` 159:9016）．タブに昇格してもWebContentsは同じである | 読んだだけ |
| Little Window | popupの`Browser`のタブなので，通常のタブと同じである（`engine/ararat/ararat_window_host.mm:4533-4535`） | 読んだだけ |
| プライベートウィンドウ | 当初は再生しない．対象の判定が偽になり，サイトの動作は今と同じである．再生する場合の形は，ownerの決定の後に，非永続のdata storeで作成する | ownerが決める |
| プロファイルの削除，閲覧データの消去 | 3.7節 | 未実装．データの消し方を変えるので，別のレビューが必要である |
| media card | Chromiumの要素は通常どおりMediaSessionに登録される．音が出ている状態は`WebContents::MarkAudible()`で作成するので，media cardの条件（`engine/ararat/ararat_tab.mm:369-374`）を満たす見込みである．変更は加えない | MediaSessionが操作できる状態で再生中になり，音が出ている状態も付く事を，browser testで確認した．cardの表示は未確認 |
| 終了と復元 | 終了ではbrowser processと一緒にWKWebViewが終わる．復元はChromiumのタブの復元のままで，再生の状態は復元しない | 読んだだけ |
| 自動アーカイブ | coreは，最後に選んだ時刻だけで判定し，音が出ているかを見ない（`core/ararat-core/src/edit.rs:2101-2131`）．再生中のタブもアーカイブされ，その時に再生は止まる．Chromiumが再生するタブと同じ動作である | 読んだだけ．変更しない |
| 拡張機能 | ページへのスクリプトの注入と，ライセンスサーバーへの通信の遮断は，今と同じに動作する．メディアの区間の通信も，種類が`media`の要求として遮断できる（4.1節）．要素から音を取り出す機能は，音がChromiumを通らないので動作しない | 4.1節 |
| Chromiumのプロキシ | 区間はChromiumが取得するので，プロファイルのプロキシの設定に従う．プロキシを経由する接続では，接続先のアドレスを確認できないので，最初は区間を取得しない（4.1節の6）．プロキシを使うプロファイルでは再生できず，理由を表示する（3.9節） | 読んだだけ．続けるかはownerが決める |

### 3.6 寿命と曲送り

browserが，文書ごとに次の物を持つ．CompassはCDMが再生ページを持ち続け，再生ページからの通知をその時点のプレイヤーに渡すので，曲送りと異常の後の状態が決まらない（1.3節）．Araratは，読み込みごとに世代の番号を付け，再生ページとの間の全部のメッセージに付ける．

| 物 | 作成される時 | 破棄される時 | 持ち主 |
| --- | --- | --- | --- |
| 文書の状態 | Safariを名乗って対象のURLをcommitした時 | 文書の破棄 | 文書（`DocumentUserData`） |
| 再生ページ（WKWebView） | 読み込み（`CreatePlayer`） | 文書の破棄，rendererの終了，WebKitの終了，設定を切った時，data storeが削除待ちになった時（3.7節） | 文書の状態 |
| プレイヤー | rendererのURL用のdemuxerの作成 | Mojoの切断，別のプレイヤーへの交替，再生ページの破棄 | 文書の状態 |
| 読み込みの世代 | プレイヤーの作成（`CreatePlayer`）ごとに1増える | 次の`CreatePlayer`，再生ページの破棄 | 文書の状態 |
| CDM | BlinkのMediaKeysの作成 | Mojoの切断（MediaKeysが回収された時），文書の破棄 | 文書の状態 |
| 鍵の要求 | 現在の`<video>`の`webkitneedkey` | sessionに結び付けた時，世代の交替，再生ページの破棄 | 文書の状態．browserが，文書の中で重ならない番号を付け，番号ごとに初期化データを覚える |
| session | `CreateSessionAndGenerateRequest` | ページの`close`，世代の交替，再生ページの破棄，CDMの破棄 | CDM．作成の時の世代と，結び付けた鍵の要求を記録する |

決まりは次の9つである．

1. 文書ごとに，再生するプレイヤーは1つである．最後に作成したプレイヤーが再生する．プレイヤーの作成が読み込みを兼ね，1つのプレイヤーは1つのプレイリストだけを読み込む．
2. プレイヤーの作成のたびに世代を1増やす．再生ページは，世代ごとに新しい`<video>`を作成し，前の`<video>`を止めて外す．前の世代のWebKitの鍵とsessionは，その時に全部閉じる．browserは，番号を増やす前に，前の世代の未完了の要求を失敗で返し，sessionを閉じ，再生ページの準備を待たせていたメッセージを捨てる．このため，失敗した`create`が送る`close`には前の世代の番号が付き，準備が終わった再生ページには最後の`load`だけが届く．
3. browserから再生ページへの操作と，再生ページからの通知は，世代の番号を持つ．番号が現在の世代と違う通知は捨てる．再生ページは，`<video>`ごとのlistenerが作成の時の番号を持つので，前の`<video>`が遅れて出したイベントに新しい番号は付かない．
4. browserは次のプレイリストを受理すると，前のプレイヤーへの操作を打ち切り，`OnReplaced`を1回送る．Blinkは前の要素を一時停止し，プレイヤーを解放する．要素の音源と再生位置は残す．
5. sessionは，作成の時の世代に属する．世代が替わると，browserはそのsessionを閉じ，`OnSessionClosed`を1回送る．browserが持っていないsession，閉じたsessionへの`update`と`remove`は，再生ページに送らずに失敗で返す．`close`は成功で返す．再生ページが`create`に答える前のsessionも，まだ無い物として同じに扱い，そのsessionの通知は捨てる．CDMは，最初に登録された`ContentDecryptionModuleClient`だけに通知し，登録の前の作成は失敗で返す．
6. CDMは再生ページを持たない．要求のたびに，文書の現在の再生ページを使う．再生ページの再作成は，次の読み込みだけで行う．sessionの作成には現在の世代の鍵の要求が必要で（決まり8），再生ページが無い時は要求も無いためである．再作成の後の最初のsessionの作成で，新しい再生ページにそのCDMのWebKitの鍵を作成する．
7. Chromiumの要素には，FairPlayのMediaKeysを関連付けない．Safariの層の`webkitSetMediaKeys`は，`webkitKeys`の値を替えるだけで，Blinkの`setMediaKeys`を呼ばない．再生ページは，sessionの作成の時に，そのCDMの鍵を現在の`<video>`に付ける．Araratの`media::Renderer`は，`SetCdm`にはどのCDMでも失敗を返す．
8. sessionの作成は，答える鍵の要求の番号を持つ．番号は，Safariの層が，ページが`createSession`を呼んだ時に，内部のMediaKeysを待つ前に決める．browserは，その番号の要求が現在の世代にまだ結び付かずに残っていて，データがその要求の初期化データで始まる時だけ，再生ページに送る．送る時に，その要求をsessionに結び付ける．当てはまらない作成は，再生ページに送らず，`<video>`の鍵も替えずに，失敗で返す．
9. 文書の状態は，その文書がタブに表示中のトップレベルの文書で，機能が使える時だけ，プレイヤーとCDMを作成し，対象の文書だと答える．back/forward cacheの中の文書と，破棄を待つ文書には作成しない．

決まり8の理由は次のとおりである．Safariの層の`createSession`は，内部のMediaKeysの作成を待ってからbrowserに届く（`safari_page.js:283-309`）．その間に曲が替わると，前の曲の要求が新しい世代に届き，作成の時の世代を記録するだけでは，新しい`<video>`の鍵が前の曲のCDMの物に替わる．初期化データの照合だけでも足りない．同じ曲を読み込み直した時は，前後の初期化データが同じなので，遅れて届いた前の曲のsessionが，新しい曲の要求を使ってしまう．WebKitは，旧式のsessionを，その`<video>`が待っている鍵の要求に，データの先頭の鍵のURIで1回だけ結び付ける（WebKitの公開ソースの`CDMSessionAVFoundationObjC::generateKeyRequest`と`takeRequestForKeyURI`．mainを2026-12-27に読んだ．2.1節の確認2の結果と合う）．browserは，同じ照合を，鍵を替える前に行う．Safariで通る`createSession`のデータは，鍵の要求の初期化データで始まるので，この照合はSafariで通る要求を拒否しない見込みである．Spotifyのデータの形は，段階3の前半で記録する（2.2節）．

番号は次のように運ぶ．browserは，初期化データの前に32ビットの番号（ビッグエンディアン）を付けて，rendererに渡す．Safariの層は，`encrypted`のイベントから番号を外して覚え，ページには元の初期化データだけを見せる．`createSession`のデータの先頭と一致する要求のうち，最も長い物，同じ長さなら最後に届いた物を選び，番号を包みの中に入れる．一致する物が無い時の番号は0で，browserが拒否する．覚える要求は，browserの上限と同じ64件までである．再生ページに渡す`create`のデータには番号を入れない．番号は，rendererを信用するための物ではない．browserは，番号とデータの両方を，自分の記録と照合する．

決まり7の理由は次のとおりである．URLの再生では，Chromiumの側の関連付けは復号に使われない（`webkit_renderer.cc:79-103`，`webkit_player.html:222-226`）．一方で，Blinkは，既にMediaKeysがある要素に別の物を設定する時と外す時に，最初に現在の物を外そうとし（`third_party/blink/renderer/modules/encryptedmedia/html_media_element_encrypted_media.cc` 159:203-229），`WebMediaPlayerImpl`はそれを拒否する（`web_media_player_impl.cc` 159:1674-1688）．Compassはこの拒否をpatchで外している．Araratは関連付けそのものを行わないので，拒否は起きず，patchも不要になる．本物のSafariでも，旧式の`webkitSetMediaKeys`は標準の`mediaKeys`を変えない．ページから見える違いは，標準の`video.mediaKeys`が空のままになる事である．再確認は，鍵を外した後と交換した後も前の鍵のsessionが使える事を，Safariとの違いとして挙げた．同じWebKitのソースでは，鍵の応答はsessionが結び付いた読み込みの要求に届き（`update`），sessionの解放は何もしない（`releaseKeys`）．要素から鍵を外す操作が，届いた鍵を取り消す処理は見つからなかったので，下の表の該当の2行は変えない．実際の鍵では確かめていない．

決まり4は文書ごとに1曲だけ再生するAraratの制約に合わせた．HTML Standardの4.8.11.8節では，`play()`の手順は別の要素を停止しない．macOS版Safariでも，再生が許可された通常の`<audio>`は同時に再生できると判断した．WebKitの公開ソース（main，2026-12-29確認）では，`MediaSessionManagerInterface::resetRestrictions`は音声に制限を設けず，Macで使う`MediaSessionManagerCocoa`も同時再生を禁止していない．`enforceConcurrentPlaybackRestriction`が他の要素を一時停止するのは，`ConcurrentPlaybackNotPermitted`が指定された場合に限る．Safari実機での動作は未確認である．

出来事ごとの動きは次のとおりである．

| 出来事 | browser | 再生ページ | Spotifyのページから見える結果 |
| --- | --- | --- | --- |
| 同じ要素に新しい`src`（曲送り） | 新しいプレイヤーが再生する側になり，世代が1増える．前のプレイヤーの切断が後から届いても，何も変わらない | 新しい`<video>`を作成する．前の`<video>`，鍵，sessionを破棄する | 前の曲のsessionが閉じる．新しい曲の`webkitneedkey`が届く |
| 再生中に，別の要素が読み込む | 前のプレイヤーに交替を通知する | 同じ | 前の要素は`paused=true`，`error=null`，`ended=false`になり，`timeupdate`，`pause`の順に通知する．新しい要素の音だけが続く |
| ページが前の要素の`play()`を呼ぶ | その音源を再び読み込むと新しい世代になる | 対応する`<video>`を作成する | 音源が有効なら一時停止した位置から再開し，それまで再生していた要素が一時停止する |
| 前の曲の鍵の応答が，曲送りの後に届く | sessionは閉じているので，失敗で返す | 届かない | 前の曲のsessionに`webkitkeyerror`が出る．新しい曲には影響しない |
| 前の曲の`createSession`が，曲送りの後に届く（内部のMediaKeysの作成を待つ間に`src`が替わった） | 番号の要求が現在の世代に無いので，失敗で返す．前後の初期化データが同じ時も同じである | 届かない．`<video>`の鍵は替わらない | 前の曲のsessionに`webkitkeyerror`が出る．新しい曲には影響しない |
| 再生ページの準備の間に，曲送りをする | 前の世代のメッセージを捨て，未完了の要求を終了する | 最後の`load`だけが届く | 前の要素で待機中の`play()`は`AbortError`で拒否される．要素にも`<source>`にも`error`イベントは発生しない |
| プレイヤーの切断（要素の破棄） | そのプレイヤーの未完了の要求を失敗で1回ずつ終え，枠を空ける．`stop`を送る | `<video>`を止めて空にする．再生できるまでの待機も終える | なし |
| 前の曲の`seeked`，`ended`，`state`，`error`が遅れて届く | 世代が違うので捨てる | 変化なし | 影響しない |
| `webkitSetMediaKeys(null)` | 届かない | 変化なし．鍵はsessionが閉じる時に破棄される | `webkitKeys`が`null`になる |
| 鍵Aを付けた要素に鍵Bを付ける | 届かない | Bで最初のsessionを作成する時に，現在の`<video>`の鍵をBに替える | `webkitKeys`がBになる |
| `src`を替えた後，同じ鍵で新しいsessionを作成する | 新しい世代のsessionとして記録する | 現在の`<video>`に，そのCDMの鍵を新しく作成して付ける | 新しい`webkitkeymessage`が届く |
| MediaKeysが回収される（CDMの切断） | そのCDMのsessionを閉じ，未完了の要求を失敗で1回ずつ返す | そのCDMの鍵とsessionを破棄する | なし |
| rendererのクラッシュ | プレイヤーとCDMが全部切断される．文書の状態は次のnavigationまで残るが，再生ページはこの時に破棄する | 破棄 | タブがクラッシュの表示になる |
| WebKitのprocessの終了 | 再生ページを破棄する．再生する側のプレイヤーにエラーを返す．全部のsessionを閉じ，未完了の要求を失敗で1回ずつ返す | 次の読み込みで再作成する | 要素が`error`になる．ページが読み込み直せば，同じMediaKeysで新しいsessionを作成できる |
| タブの消音の変化 | 現在の`<video>`に反映する．新しい`<video>`の作成の時にも反映する | `muted`を設定してから読み込む | なし |
| 設定を切る，data storeが削除待ちになる | 再生ページを破棄する．新しい作成を拒否する | 破棄 | 要素が`error`になる．理由を表示する（3.9節） |

同時に2つの要素を再生する形（要素ごとに`<video>`を持つ形）は，今は作成しない．Spotifyがその形を使うかは段階3で記録する（2.2節）．必要になった時は，CDMとプレイヤーの対応をbrowserが知る必要があるので，決まり7を外し，3.4節の「戻し方」のpatchを加える．

### 3.7 消し方

WebKitのdata storeは，Chromiumのプロファイルのディレクトリの外にあり，FairPlayの端末の識別が入る見込みである（`docs/design/webkit-player.md:494-498`．Apple TV+での観察で，Spotifyでは未確認）．Compassに削除の処理は無い．公開のAPIには次の制約がある．

- `dataStoreForIdentifier:`は，存在しないdata storeを作成する（`WKWebsiteDataStore.h:104-109`）．存在の確認には使えない．
- `removeDataStoreForIdentifier:`は非同期で，失敗する場合がある．そのdata storeを使うWKWebViewを先に解放する必要がある（`:111-117`）．
- `fetchAllDataStoreIdentifiers:`が返す識別子には，どのプロファイルの物かの情報が無い（`:119-123`）．
- 種類を指定した消去（`removeDataOfTypes:modifiedSince:`）には，終わりの日時が無い（`:76-82`）．FairPlayの端末の識別がどの種類に入るかも分かっていない．

このため，消す単位はdata storeの全体だけにする．種類と期間を指定した消去は使わない．区間はChromiumが取得するので（4.1節），WebKitはCDNのCookieを受け取らない．独自のschemeで渡した区間を，永続のdata storeでWebKitがMediaCacheに保存するかは未確認である．

#### 再生前の一覧取得と削除

起動時の復旧や「Clear All」では，最初の再生より先にdata storeを操作する．`LoadProtectedMediaWebKit`はメインスレッドでWebKitを読み込み，公開APIの`WKPreferences`を1個生成して保持する．一覧取得のためにWKWebViewやdata storeを作成する必要はない．

WebKitの公開ソース（`main`，2026-12-29確認，パスは`Source/`から）で，次の呼び出しを確認した．

- `WebKit/UIProcess/API/Cocoa/WKPreferences.mm`の`init`は`WebPreferences`を構築する．基底クラスの`API::Object`はコンストラクターで`InitializeWebKit2`を呼ぶ（`WebKit/UIProcess/WebPreferences.h`，`WebKit/Shared/API/APIObject.cpp`）．
- `WebKit/Shared/Cocoa/WebKit2InitializeCocoa.mm`は初期化がメインスレッドであることを検査し，`WTF::initializeMainThread`を一度だけ呼ぶ．`WTF/wtf/MainThread.cpp`と`RunLoop.cpp`で現在のRunLoopをメインのRunLoopとして登録する．
- `WebKit/UIProcess/API/Cocoa/WKWebsiteDataStore.mm`の一覧取得と削除は，クラスメソッドから直接C++の処理を呼ぶ．`WebKit/UIProcess/WebsiteData/Cocoa/WebsiteDataStoreCocoa.mm`はメインのRunLoopからの呼び出しを前提とし，ディスク操作後に`RunLoop::mainSingleton()`へ完了処理を送る．`dlopen`とクラスの検索だけでは，この送信先が未登録のままである．

この初期化順はWebKitの実装に依存する．`protected_media_unittests`の`ProtectedMediaStoreTest.ListsStoresBeforeFirstPlayback`では，新しいプロセスで再生せずに一覧を取得し，メインスレッドで結果を受け取れることを確認する．

#### 所有の記録

Local Stateに，data storeごとの記録を持つ．プロファイルのディレクトリが消えた後も残る必要があるので，既存の削除の記録（`prefs::kAraratProfileDeletions`）と同じ場所に置く．

| 項目 | 内容 |
| --- | --- |
| 識別子 | 乱数のUUID．プロファイルのパスからは作成しない |
| 持ち主 | アプリのbundle ID，ユーザーデータのディレクトリの同一性，プロファイルのディレクトリの名前と同一性．同一性は，既存の削除が使う，ボリュームのUUID，inode，作成時刻の組である（`engine/ararat/ararat_profile_deletion.mm:81-101`） |
| 作成の時刻，使い終えた時刻 | 期間を指定した消去の判定に使う．使い終えた時刻は，再生ページを作成する時に空にし，そのdata storeを使う最後の再生ページを破棄した時に書く |
| 削除待ち | 消す事が決まったかを表す真偽値．削除待ちのdata storeは，二度と開かない |

記録を書いた時は，ディスクから読み戻して確認してから，次に進む．`CommitPendingWrite`の完了は，書き込みの成否を返さない（`components/prefs/json_pref_store.cc` 159:299-325）．既存の削除の記録と同じ形にする（`engine/ararat/ararat_profile_deletion.mm:146-151`，`:452-466`）．確認できない時は，data storeを作成せず，削除を進めず，失敗を返す．

| 状態 | 入る時 | する事 |
| --- | --- | --- |
| 記録だけ | 初めての再生．記録を書き，読み戻して確認する | 確認の後に`dataStoreForIdentifier:`を呼ぶ．記録の無いdata storeはできない |
| 使用中 | 再生ページの作成 | 使い終えた時刻を空にする |
| 削除待ち | 消去か削除が対象にした時．記録の削除待ちを真にして書き，読み戻して確認する | そのdata storeを使う再生ページを全部破棄し，新しい作成を拒否する．その後に`removeDataStoreForIdentifier:`を呼ぶ |
| 削除済み | 削除が成功した時．エラーの時は，識別子の一覧にその識別子が無い事を確認できた時 | 記録を消す |
| 削除待ちのまま | 削除の期限までに成功も一覧からの消失も確認できなかった時 | 記録を残し，失敗を呼び出し元に返す．次の起動と次の消去で，もう一度削除する |

開くのは，持ち主の3つが今のprocessと一致する記録だけである．消すのは，削除待ちが真で，bundle IDとユーザーデータのディレクトリが一致する記録だけである．一致しない記録と，同一性を取得できない記録は，ほかの持ち主の物として扱い，開かず，消さず，書き換えない．その時の再生は，新しいUUIDの記録から始める．こうするのは，ユーザーデータのディレクトリを複製した時（記録とUUIDも複製される）と，同じディレクトリを別の版で開いた時（StableとPreviewはbundle IDが違う．`macos/scripts/release-version.sh:12-21`）に，元のdata storeを消さないためである．

プロファイル単位で削除待ちを作るのは，閲覧データの消去，プロファイルの削除の確定，起動時の再開（下の表）の3つである．同一性の不一致からは作らない．プロファイルのディレクトリがAraratの外で消された時は，data storeが残る（4.3節）．削除待ちにした後の次の再生は，新しいUUIDの記録から始める．削除に失敗したdata storeがあっても，再生は止めない．一覧にある未知の識別子を消すのは，利用者が全プロファイルの消去を確認した時に限る（3.9節）．

Local Stateが壊れていると，Chromiumは空の設定で起動を続ける（`components/prefs/json_pref_store.cc` 159:83-94）．機能が無効でも，`PrefService::GetInitializationStatus`がエラーを返した時と，所有の記録の形式を読み取れない時は，Local Stateに`lost`を書く．この起動で記録しないと，ChromiumがLocal Stateを書き直した後は破損を検出できない．ファイル自体が無い場合は新規作成と区別できない．

WebKitの一覧が空か，一覧の全識別子に有効な所有の記録があれば，`lost`を解除する．不明な識別子がある間は，プロファイルの削除と，Spotifyを含むメディアのライセンスの消去に失敗を返す．設定で「再生用のデータを全部消す」を選ぶと，一覧の識別子を全部削除して`lost`を解除する．この操作では同じアプリのほかのユーザーデータのディレクトリの分も消えるので，画面にその旨を書く．

所有の記録が空で`lost`も無ければ，ユーザーデータのディレクトリがシンボリックリンクで同一性を取得できなくても，WebKit側の消去は成功とする．記録がある時に同一性を取得できなければ，消去は失敗する．

WKWebViewを解放した直後は，WebKitのネットワークプロセスがまだdata storeを使用している場合がある．VMでは停止から約6ms後の削除に失敗し，約60〜130ms後に成功した．個別の消去でも「Clear All」でも，削除に失敗したら一覧を取得し，対象のUUIDが残っている場合に限り100ms後に同じUUIDの削除を再試行する．「Clear All」では最後に一覧を取得し直し，対象が1件も残っていないことを確認する．

WebKitの公開ソースでは，`WebsiteDataStoreCocoa.mm`が使用中とディスク上の削除失敗に別の説明文を返す．`WKWebsiteDataStore.mm`はどちらも同じドメインの`WKErrorUnknown`に変換し，説明文を`NSLocalizedDescriptionKey`に入れる．公開ヘッダーの`WKWebsiteDataStore.h`には説明文の規定がない．文言の変更で使用中の再試行を打ち切るおそれがあるため，説明文で判別しない．ディスク上の失敗が続く場合も1件につき最長30秒間，再生開始が待たされる．再生ページの準備が15秒を超えると，再読み込みを促す表示が出る．

閲覧データとサイトのデータの消去と「Clear All」は，実行中を含めて2件まで受け付ける．3件目には直ちに失敗を返し，後から実行しない．プロファイルの削除と起動の時の再開は，同期などで一度に3件以上になるので，この制限から除き，順番に実行する．

各消去の期限は，その処理がキューの先頭で実行を開始した時点から数える．起動時の復旧は5秒，閲覧データの消去，プロファイルの削除と「Clear All」は各30秒である．先行する消去が30秒を使い切っても，次の消去には改めて30秒を割り当てる．削除と再試行，識別子の一覧の取得には同じ期限を使う．期限を過ぎたら起動を続け，消去と削除では失敗を一度だけ返す．未確認の削除待ちと`lost`は残す．遅れて届いた成功応答では記録を変更せず，次の消去か起動で削除を再試行する．既に消えていれば，一覧で不在を確認してから記録を消す．

ホストのMacのライブラリに検査用のdata storeを残さないため，`--ararat-check`と`--ararat-screen`での再生には非永続のdata storeを使う．例外は使い捨てのVMで動かす`--ararat-check=media-store`だけである．この検査はホストでの起動を拒否する．通常の再生ではUUIDのバージョンを4，検査では8に固定し，互いの識別子を開いたり消したりしない．

#### プロファイルの削除

既存の削除の状態の流れ（`engine/ararat/ararat_profile_deletion.mm`）に，次の3か所で参加する．

| 既存の段階 | 加える処理 | 場所 |
| --- | --- | --- |
| 削除の確定（窓を閉じ，プロファイルのホストを解放する所） | そのプロファイルの記録を全部削除待ちにし，読み戻して確認してから，再生ページを破棄する．既存の確定はcoreのストアに書かれ（`macos/Sources/Ararat/ProfileDeletion.swift:230-243`），Local Stateとは別の書き込みなので，確定の後，この書き込みの前に終了する場合がある | `:633-650` |
| 登録を解除した後（`finishUnregistered`） | `marked`は従来どおりChromium側の削除の進行を表す．WebKitの削除が成功するまで所有の記録を残し，記録を消した事を読み戻して確認するまで，coreに完了を返さない．失敗した時は再試行を受け付ける | `ararat_profile_deletion.mm`の`completeDeletion` |
| 起動時の再開 | coreで削除待ちのプロファイルと，前の版で削除して`marked`が真のプロファイルを対象にする．取消済みの記録を除き，削除記録と名前と同一性が一致するプロファイルのdata storeを削除待ちにする．以前からの削除待ちも含め，窓を開く前に削除を試みる | `ararat_protected_media_store.mm`の`Erase` |

同じパスに新しいプロファイルが作成された場合（`:325-355`），新しいプロファイルは同一性が違うので，別の記録と別のUUIDになる．前のプロファイルの記録は削除待ちのまま処理され，新しいプロファイルのdata storeには触らない．

#### 使い捨てのVMでの検査

既存のProfile deletionの検査（`docs/vm-checks.md`）と別に，`vm-media-fixture.rb`を`vm-media-store.sh`と同じディレクトリに置き，VM内で`bash macos/scripts/vm-media-store.sh /path/to/Ararat.app`を実行する．再生には合成した無音の音声を使う．この検査だけで`--noerrdialogs`を指定し，Local State破損時のダイアログで検査が停止するのを防ぐ．`failure`は2回の期限切れを待つため，検査全体の制限時間を60秒から120秒に延ばす．

| ケース | 確認する動作 |
| --- | --- |
| `unused`，`clear`，`immediate`，`live` | 未使用のプロファイルの消去と削除が成功する．期間とサイトで対象を限定できる．再生開始直後のCookieの消去と，再生中のプロファイルの削除が，WebKitの「使用中」で失敗しない |
| `busy`，`timeout` | 検査用のdata storeが最初の3回は「使用中」を返す．`busy`では4回目から実際に削除する．`timeout`では4回目の成功応答を30秒の期限後の次の操作まで保留し，削除待ちの記録が消えないことを確認する |
| `queued` | 2プロファイルの閲覧データの消去を続けて要求する．1件目が時間切れになっても対象の記録とdata storeが残り，2件目は最初の3回の「使用中」の後に削除に成功する．同時に要求した3件目の「Clear All」は，1件目の完了前に失敗する |
| `intent`，`pending`，`marked`，`removed` | 削除の確定直後，削除待ちの保存後，`marked`の保存後，WebKitの削除後に所有の記録を消す前の各時点で終了しても，次の起動で削除が完了する |
| `copy`，`reuse`，`legacy` | 複製とパスの再利用では元のdata storeが残る．前の版の削除記録と名前と同一性が一致したプロファイルのdata storeだけが消える |
| `lost`，`disabled` | Local Stateを壊した後は，機能が無効の起動でも消去に失敗し，再度有効にしても失敗を検出できる |
| `failure`，`stalled` | `failure`では使用中のまま個別の消去と「Clear All」がそれぞれ30秒で失敗する．次の再生には別のUUIDを使い，解放後は再試行できる．`stalled`では起動時の一覧取得の成功応答を再試行まで保留しても，5秒の期限後に次の操作が進み，前の応答で`lost`が消えない |

`cache`では，VM内のサーバーからUnixドメインソケットで無音のAACを受け取り，永続のdata storeでHLSを再生する．最初の区間は検査ごとに生成する鍵でAES-128暗号化し，次の区間は暗号化しない．両区間で再生時刻が進むことと，別のプレイリストの架空の`skd`で`webkitneedkey`が届くことを確認する．実際のFairPlayの鍵は使わない．

アプリの終了後，data storeを消す前に，対象のディレクトリが存在することを確認し，`~/Library/WebKit`以下で暗号文の一部と各区間に埋め込んだ乱数を検索する．一致した場合は種類だけを報告して失敗とする．検出できるのは検査時点で同じバイト列が残る場合に限る．

手元のSDKの公開ヘッダー（`WKWebsiteDataStore.h`，`WKWebViewConfiguration.h`）には，永続のdata storeでMediaCacheだけを無効にする設定は見当たらない．区間が残る場合は，独自のschemeの応答に`Cache-Control: no-store`を指定して再検査する．この指定がMediaCacheに効くかは未確認である．

#### VMで準備の完了後に終了しない場合

2026-12-29のVM検査で，`seed`が成功を出力した後にプロセスが終了しない事例が7回あった．単独で10回実行したときには再現せず，異常終了の直後の起動で1回再現した．

`seed`は新規の2つのプロファイルで再生ページを開いて閉じ，保存の完了を待ち，WebKitの一覧と終了時刻を確認してから成功を返す．WebKitは一覧取得前に初期化済みで，削除も呼び出さない．初回の一覧取得時の異常終了や削除時の「使用中」とは別の問題である．

`MediaStoreCheck.run`は結果を出力した後，`AraratFinishSliceCheck`から`AraratQuit`を呼び，ChromiumのUIスレッドに`chrome::AttemptExit`を登録する．通常の⌘QはAppKitまたはChromiumのユーザー操作から終了確認を経て，検査と共通の`AppController`の終了処理に入る．採取したスタック（`hang-seed2.txt`）ではメインスレッドがAppKitのイベント待ちにあり，終了要求の実行と，終了を保留するKeepAliveの解放のどちらまで進んだかは分からない．⌘Qで同じ停止が起きるかは未確認である．

再発時は，台本が失敗時に出力する`ararat-teardown`の行を確認する．`AttemptExit posted=1`の後に`AttemptExit entered`がなければ，登録した終了処理が実行されていない．終了要求から5秒後にもプロセスが動いていれば，メインキューで終了要求の状態（`trying`），終了処理の開始（`shutdown`），KeepAliveの種類と件数を記録する．`trying=1 shutdown=0`なら残っているKeepAliveを，`shutdown=1`なら`main message loop returned`と`ChromeMain returned`の有無を確認する．

#### 閲覧データの消去

消去の経路ごとに，Chromiumがメディアのライセンスを対象に含めるかが違う．

| 経路 | メディアのライセンス | 場所 | Araratの扱い |
| --- | --- | --- | --- |
| 設定の「Cookieとその他のサイトデータ」 | 含む | `engine/ararat/ararat_privacy.mm:155-185`，`chrome/browser/browsing_data/chrome_browsing_data_remover_constants.h` 159:61-74 | 下のhookが受ける |
| Araratのサイト単位の消去 | 含まない（Cookie，DOMの保存，キャッシュだけ） | `engine/ararat/ararat_site_settings.mm:312-344` | 対象にメディアのライセンスを加える．hookが受ける |
| `Clear-Site-Data`ヘッダー | 含まない | `content/browser/browsing_data/clear_site_data_utils.cc` 159:107-115，`:135-154` | 消さない．Chromium自身のライセンスと同じ扱いである |
| 拡張機能のbrowsingData API | 含まない．APIのデータの種類は，どれもメディアのライセンスに対応しない | `chrome/browser/extensions/api/browsing_data/browsing_data_api.cc` 159:53-96 | 消さない．同上 |

hookは，Chromiumがメディアのライセンスを消す所（`chrome_browsing_data_remover_delegate.cc` 159:1261-1312）に置き，Chromiumの非同期のタスクとして参加する（`CreateTaskCompletionCallback`，159:1730-1738．種類は既にある`kCdmLicenses`）．通知だけでは，WebKitの側の失敗を呼び出し元に返せない．

| 判定 | する事 |
| --- | --- |
| 消去の対象が`https://open.spotify.com`を含まない（サイトの指定，除外の指定の両方をChromiumのfilterで判定する） | 何もしない |
| 含み，そのプロファイルのdata storeの「作成の時刻から使い終えた時刻まで」が消去の期間と重なる．使い終えた時刻が空の時（再生中，または前回が異常終了）は，現在まで使っている物として扱う | そのdata storeを削除待ちにして削除する．期間の一部だけを使っていても，全体を消す |
| 含み，期間と重ならない（消去の期間より前にしか使っていない） | 残す |
| 削除が「削除待ちのまま」で終わった | メディアのライセンスの消去の失敗として返す．Araratの画面は，既存の失敗の表示を出す |

期間を指定した消去は，Chromiumの側では期間の中のデータだけを消す．Araratのdata storeは，期間と重なれば全体を消す（2026-12-29に決定）．次の再生でSpotifyに新しい端末として登録され直す場合がある．

機能が有効な時，所有の記録がある時，Local Stateの破損を検出した時は，サイト単位の消去にメディアのライセンスを加える．Spotify以外のサイトでも，そのサイトのChromium自身のライセンス（Widevine）が消去の対象になる．機能が無効で記録も破損も無い時は，従来の消去の対象を変えない．

サイト単位の消去でも，消去に失敗した種類があれば，閲覧データの消去と同じ失敗の表示を出す．Cookie，サイトの保存データ，キャッシュの失敗も，Chromiumが失敗を返せば再試行できる．アプリやプロファイルの終了に伴う中断や，利用者が既にそのサイトの画面を離れた場合は表示しない．

### 3.8 状態の同期と時刻

時刻は，再生ページの報告と，その間の外挿でChromiumの要素に反映する．再生ページは，再生中の報告を`timeupdate`で送る．非表示のページでもtimerのように間引かれず，約0.25秒ごとに届くためである（2.1節）．Compassの外挿には上限が無いので，報告だけが止まった時にも，Chromiumの側の時刻が進み続ける（`webkit_renderer.cc:169-176`，`:214-226`）．時刻の進みを見る検査は，この状態を再生の成功と誤って判定する．Araratは，最後の報告から2秒を超えて外挿しない．超えた時は時刻を止め，buffering stateを「データ待ち」にする．2秒は，段階2で計測した報告の間隔（最大で約0.3秒）に対して余裕があるので，変えない．

Compassには，WebKitが自分で止まった時の処理が無い．メディアキーがWebKitに直接届く場合と，スリープでWebKitが止まる場合に，ページは再生中と表示し，音は止まる．段階2で，WebKitが自分をNow Playingに登録する事を確認したので，browserに次の処理を入れた．

- 再生ページが，指示していない一時停止（`paused`）を報告したら，そのタブの`content::MediaSession`を`Suspend`する．要素が一時停止になり，ページの表示が合う．
- 指示していない再生の開始（`resumed`）を報告したら，`Resume`する．

この処理はpatchが不要である．検査では，再生ページの`<video>`を直接止めて，同じ状態を作る．本物のメディアキーとスリープでの動きは，2.2節のとおり残る．スリープの間は，外挿の上限の2秒で時刻が止まり，復帰の後は次の報告で合う見込みである．

### 3.9 Swiftの画面と文

Settings › Websitesの「Play Spotify with the macOS player」は既定で無効である．説明は「When on, Ararat identifies itself as Safari on open.spotify.com. Restart Ararat after changing this setting.」とする．有効にする時も無効にする時も，Araratを再起動すると反映される．起動時にbrowserとrendererで同じ機能を有効にするためである．

この設定はMacごとに利用者が選ぶ．このMacのプレイヤーを使い，SpotifyにSafariと伝える範囲は再生ページに限る（5.1節）．サイトごとの例外と同様に同期の対象外とし（`docs/sync-protocol.md`），このアプリの`UserDefaults`に保存する．同期する8種類のサイトの既定値には加えない．

#### 通知とSite controls

表示中のタブで再生できなかった時は，その窓に5秒間，次の文を表示する．エンジンは文書ごとに通知した理由を記憶する．曲を読み込み直しても，別の理由で失敗しても，同じ理由の通知は再生時刻が進むまで繰り返さない．Site controlsには通知の有無にかかわらず，直近の理由を表示する．再生中に時刻が進むか，別の文書に移動すると，理由と通知の記録を消す．

| 理由 | 起きる時 | 英語の文 | 日本語の文 |
| --- | --- | --- | --- |
| 利用できない | 再生ページを作成できない | Spotify can’t play in Ararat on this Mac. Open Spotify in Safari. | このMacのAraratでは，Spotifyを再生できません．SafariでSpotifyを開いてください． |
| 一時的な失敗 | 準備中のデータ消去やWebKitの終了，準備の時間切れ（15秒），再作成の上限（1分間に3回）やメッセージの上限の超過 | Ararat couldn’t play Spotify. Reload the page and try again. | AraratでSpotifyを再生できませんでした．ページを読み込み直して，もう一度お試しください． |
| 鍵が拒否された | WebKitが鍵のエラーを報告した | Spotify playback couldn’t start in Ararat. Open Spotify in Safari. | AraratでSpotifyの再生を開始できませんでした．SafariでSpotifyを開いてください． |
| 時間切れ，通信の失敗 | 鍵の要求から15秒たっても鍵が使えないか，区間を取得できない | Ararat couldn’t get the data Spotify needs to play. Try again. | 再生に必要なデータを取得できませんでした．もう一度お試しください． |
| WebKitが終了した | 再生中にWebKitが終了したか，再生が止まった | Playback stopped. Reload the page if it doesn’t resume. | 再生が止まりました．再開しない時は，ページを読み込み直してください． |
| プロキシ | 区間の取得がプロキシを経由する接続になった | Spotify can’t play in Ararat through a proxy. Open Spotify in Safari. | Araratではプロキシ経由でSpotifyを再生できません．SafariでSpotifyを開いてください． |
| プライベートウィンドウ | プライベートウィンドウで再生ページを開いた | Spotify can’t play in a private window. Open Spotify in a regular window. | プライベートウィンドウではSpotifyを再生できません．通常の窓でSpotifyを開いてください． |
| 想定していない形式 | プレイリストが4.1節の構文か許可するホストに合わない | Ararat can’t play this Spotify audio format. Open Spotify in Safari. | Araratではこの音声形式を再生できません．SafariでSpotifyを開いてください． |
| 消去の開始 | 準備が完了した再生ページのdata storeが削除待ちになった | Playback stopped to clear its data. Reload the page. | データを消去するため，再生を停止しました．ページを読み込み直してください． |

再生ページのSite controlsには「Spotify sees Ararat as Safari on this page. To stop this, turn off the macOS player in Settings › Websites and restart Ararat.」と表示する．プロキシの判定には区間を取得した時のChromiumの応答を使い，手元のアドレスへの接続を拒否した場合と区別する．

#### 全プロファイルの再生用のデータを消す

所有の記録を失うと，削除を確定したプロファイルが保留になり，ほかのプロファイルも削除できない．この状態から復旧できるよう，Previewの前に，設定が無効でも使える「Clear Spotify playback data」をSettings › Websitesに置く．

確認画面の既定は「Cancel」である．「Clear All」を選ぶと，このアプリのほかのユーザーデータのディレクトリの分も消え，次の再生でSpotifyがこのMacを新しい端末として登録する可能性があると伝える．Araratは削除待ちの記録を保存して読み戻し，再生を止める．WebKitの一覧にある再生用のdata storeを削除し，同じ一覧を再取得して対象が残っていない事を確認する．その後，現在のLocal Stateからこのアプリの所有の記録と`lost`を消し，ディスクから読み戻す．別のbundle IDの有効な記録は残す．

「Clearing playback data…」の表示期限は「Clear All」を確定してから65秒である．先行する消去と今回の消去に各30秒，記録の保存と読み戻しに5秒の余裕を見込む．保存の遅延などで表示期限が先に来た場合も，失敗を一度だけ返す．未着手の消去は実行せず，WebKitへの再試行も終了する．既に開始した記録の書き込みは，次の処理と重ならないよう完了を待つ．メインキューが停止していれば，表示の更新は再開後になる．

設定の検索結果には消去の範囲を「All profiles in this app」と表示する．失敗した時は「Try Again…」で再試行できる．全件の消去が完了したら，Profilesの「Retry」で保留中の削除を再開する．消去後に再生すると再びデータが保存されるため，設定を開き直した時は「Playback data cleared.」の表示をLibraryにデータが残る旨の説明に戻す．

#### 段階5の検査

曲の読み込みだけで理由が消えることを前提にした`ClearingAnOpenPlayerLeavesAReasonUntilTheNextLoad`を`ClearingLeavesAReasonUntilPlaybackAdvances`に書き換えた．`WebKitEndsAndTheTrackReloads`でも，曲を読み込んだ時点では理由が残り，再生時刻が進むと消えることを確認する．

通常の起動引数でも有効にできる事を前提にした`EnabledFeaturesTest.WhatIsPassedAtLaunchJoinsWhatAraratNeeds`は，`TheOldSwitchCannotOptIntoSpotifyPlayback`に書き換えた．使い捨てのVMで起動条件を検査する`media-store`だけが検査用の指定を使う．`ProtectedMediaElsewhereTest.PRE_IsTheSameAsWithoutIt`は機能が無効の時に，手元のサーバーの再生ページと対象外のページで，要求ヘッダーとページから見える値が一致する事を確認する．

| 画面の検査 | 画面の写しの名前 |
| --- | --- |
| `--ararat-screen=settings-websites` | `settings-websites-websites`，`settings-websites-spotify-on`，`settings-websites-playback-clear-confirmation`，`settings-websites-playback-clear-retry` |
| `--ararat-screen=toasts` | `toasts-playback` |
| `--ararat-screen=site-controls` | `site-controls-spotify`，`site-controls-spotify-failure` |

画面の検査では検査用のタブに理由を渡し，WebKitのデータの消去を拒否する．実際の消去は使い捨てのVMの`vm-media-store.sh`で検査する．

`clearall`では2つのプロファイルで合成音声を再生し，1回の「Clear All」で両方の再生ページが閉じ，WebKitの一覧とメモリ上およびディスク上の所有記録に対象が残らないことを確認する．失敗した場合は，最後の`stage`で失敗箇所を確認する．順に，初期データの確認（`open`），再生開始（`playing`），消去（`clearall`），両ページの終了確認（`reset`），WebKitの一覧の確認（`stores`），所有記録の確認（`records`）である．

`failure`では2プロファイルで再生中に一部の削除を失敗させ，再試行で全件消える事を確認する．`lost`では所有の記録を失った後に全件を消去し，保留中のプロファイルの削除を完了できる事を確認する．

### 3.10 段階1と段階2の実装で変えた所

| 改訂の前の設計 | 実装 | 理由 |
| --- | --- | --- |
| `DemuxerManager`がHLSの`data:`のURLを保持し，demuxerのfactoryに渡す | `media_factory.cc`が持つURLを，factoryに先に渡す | 同じURLをChromiumの2か所で持たずに済み，patchが45行ほど減る |
| 閲覧データの消去のhookを，段階0のpatchに入れる | 段階4で入れる | 段階3まで，消すデータが無い．データの消し方を変えるpatchは，別のレビューを受ける単位にまとめる |
| commitのたびに，鍵の方式の更新をもう一度流す | 使う時ごとに文書の判定を見る | 5.1節 |
| プレイヤーを作成してから`Load`を呼ぶ | 作成が読み込みを兼ねる | 1つのプレイヤーが2回読み込む事は無く，「読み込みの前」の状態が要らなくなる |
| 最初のsessionの作成でも，再生ページを作成する | 読み込みだけで作成する | 決まり8により，読み込みの前と，再生ページが無くなった後のsessionは必ず失敗する |
| 再生ページがsessionのidを付ける | browserが付ける | 再生ページが返すidの長さと重なりを検査せずに済み，返事の前に届いた通知も，どのsessionの物か分かる |
| 再生ページのエラーの文字列を固定の番号に変え，操作の名前や番号を記録する | 文字列は渡さない．鍵のエラーの番号だけをbrowserに渡し，rendererには渡さない．記録は，記録の引数を付けた起動でだけ，専用のファイルに書く（4.4節） | rendererの動作は番号で変わらない．段階3で，ownerがDevToolsを使わずに，決めた項目だけを記録するため |
| 検査を`--ararat-check`に加える | エンジンのunit testとbrowser test | 8.1節 |
| 鍵の要求を，初期化データの照合だけでsessionに結び付ける | browserが付けた番号と，初期化データの両方で結び付ける | 同じ曲の読み込み直しでは，前後の初期化データが同じである（3.6節） |
| `com.apple.fps`の問い合わせに，`skd`とAACだけを受け付ける | `cenc`，`sinf`，`skd`と，AVC，HEVC，AACを受け付ける．鍵のsessionは`skd`だけのままである | 本物のWebKitもCompassも，`cenc`か`sinf`だけの問い合わせと，映像を含む問い合わせを受け付ける．Araratだけが拒否すると，ページが「FairPlayは使えない」と判断する可能性がある（5.3節） |
| `skd`の文字列を，どの文書でも初期化データの種類として認識する | `generateRequest`が，対象の文書のmain worldのスクリプトから，同じ文書のsessionに対して呼ばれた時だけ認識する．Blinkの`media_key_session.cc`のhookを，rendererが設定する．最初は`media/base/eme_constants.cc`の文字列の変換にhookを置いた．そこから分かるのは，呼び出し元ではなく，呼び出された関数の文書である．同じoriginの子のframeや，拡張機能のisolated worldが，対象の文書のsessionを呼ぶ場合を区別できなかったので，触るファイルを1個増やして移した | `generateRequest('skd', …)`の，拒否する場所，文言，Promiseの順，入力のコピー，利用の記録を，変更前と同じにするため |
| タブの消音と音量0を，再生ページの`muted`と`volume`にそのまま反映する | 音量を1e-9（−180 dB）にする．`muted`は使わない | WebKitは，画面に出ないページで音の出ない要素を再生しない（2.1節）．消音中に曲が進まなくなる．−180 dBは，24ビットの出力の最小の段階（約−144 dB）より小さいので，音にならない |
| `data:`のHLSだけを読む | HLSのBlobも，同じ経路で読む（4.1節の1） | 段階3の記録で，Spotifyが`blob:`のURLを設定した（5.4節） |
| 記録を付けた起動でも，前の窓とタブを復元する | 記録を付けた起動では，設定に関係なく，新しい窓を1つ開く | 2回目の時に，前のタブが復元され，ownerが操作する前にSpotifyへ接続した |
| 再生ページをWebKitにリンクして作成する | 最初の再生ページを作成する時に，WebKitを`dlopen`し，classを名前で取得する | リンクすると，機能が無効の起動でもWebKitが読み込まれる |
| `inactiveSchedulingPolicy`に頼らない | `WKInactiveSchedulingPolicyNone`にする | 既定の設定では，一時停止の約10秒後にページのscriptが止まり，browserの操作に答えるまで状態が分からなくなる．公開のAPIである |
| 再生ページへの操作の呼び出しは，すぐに終わる | 要素が再生できる状態になるか，エラーになるか，`<video>`を空にするまで，`callAsyncJavaScript`の呼び出しを1つだけ終わらせない．失敗，プレイヤーの切断，曲の交替の時は，`stop`か次の`load`が`<video>`を空にするので，待機は残らない | WebKitは，呼び出しが続く間と，音が出ている間だけ，画面に出ないページのprocessを，表示中のページと同じ優先度で動かす．それ以外はbackgroundの優先度に下げる．WebKitは区間の応答を10秒しか待たないので，検査を多数同時に流したMacでは，曲が始まらない事があった（19回の検査で3回．記録を取れた1回では，ページのprocessが応答を10秒受け取れていなかった） |
| 区間の取得の失敗を，scheme taskの失敗だけで伝える | プレイヤーもエラーにする | WebKitは，途中の区間の失敗では`<video>`を`error`にせず，待ち続ける（2.1節） |
| メタデータの後のエラーを，全部`PIPELINE_ERROR_DECODE`で返す | 一度も再生できる状態になっていない時は，メタデータの後でも`DEMUXER_ERROR_COULD_NOT_OPEN`で返す | デコードのエラーでは，Chromiumは待っている`play()`を終わらせない．サイトは，鍵や最初の区間が拒否された事を，`play()`の失敗で知る事ができる |
| 返事を待つ要求の合計を8 MiBにする | 16 MiBにする | WebKitは2つの区間を同時に要求する．範囲の無い区間は4 MiBずつ枠を取るので，8 MiBでは，その間の鍵の要求が全部拒否される |
| 鍵の時間切れを，プレイヤーごとに1つの15秒で計る | 鍵の要求ごとに15秒で計る．要求の番号をsessionに結び付け，そのsessionの鍵が使える状態になった時に，その要求の時間だけを止める．sessionを閉じても止めない | 1つの時間では，2つの要求のうち1つの鍵が届くと，残りが届かなくても曲が黙って止まる．WebKitは，sessionを閉じても，答えの無い鍵の要求を待ち続ける |
| 再生ページの準備の終わりを，期限なしで待つ | 15秒で再生ページを破棄し，エラーにする | 準備が終わらない時に，要素が読み込み中のまま残らないようにするため |
| 検査の時だけ有効な起動の切り替えで，区間のホストと手元のアドレスを許可する | 切り替えを作らず，検査のコードが`GetProtectedMediaSources()`の値を替える | 製品に，接続先の検査を外す手段を持たせずに済む（7節の「検査の時の接続先」） |

### 3.11 再生ページとの約束

`ararat_protected_media_page.h`のinterfaceと，その上を流れるJSONの形である．段階2の本物の再生ページは，この形に合わせる．試験用の再生ページ（`ararat_protected_media_fake_page.cc`）も同じ形である．

- 再生ページは，factoryと`Post`の中から`Client`を同期で呼ばない．`Client`のどの呼び出しの中でも，再生ページは破棄される場合がある．
- 区間の要求は，`OnSegmentRequested`で，taskの番号，世代，表の番号を渡す．browserは，`AnswerSegment`で1回だけ答える．答えは同期で返る場合がある．`OnSegmentCancelled`を呼んだtaskへの答えは，再生ページが捨てる．
- `OnPageReady`を呼ぶまで，browserはメッセージを待たせる．待つ間に世代が替わると，前の世代の分は捨てる．15秒たっても呼ばれなければ，再生ページを破棄する．`OnPageGone`は，WebKitのprocessの終了と，ページの読み込みの失敗で呼ぶ．
- どのメッセージも`op`と`generation`を持つ．再生ページは，`load`の`generation`を，その`<video>`から出す全部のメッセージに付ける．
- `seq`のある操作には，`reply`を1回返す．`create`では，そのsessionのほかのメッセージより先に`reply`を返す．
- 必須の項目が無いか，型が違うメッセージは，browserが捨てる．下の表の項目は，`duration`，`code`，`system`のほかは必須である．
- 知らないsessionへの`close`は，何もしない．時間切れの`create`の後に届く．
- `state`の`rate`は，止まっている時に0にする．再生中は2秒より短い間隔で送る（3.8節）．`duration`は，分かるまで付けない．

| 向き | `op` | 項目 |
| --- | --- | --- |
| browserから | `load` | `url`，`muted` |
| | `rate`，`volume`，`muted` | `rate`，`volume`，`muted` |
| | `seek` | `seq`，`time`（秒） |
| | `create` | `seq`，`cdm`，`session`，`keySystem`，`type`，`data`（Base64．`createSession`のデータ） |
| | `update` | `seq`，`session`，`data`（Base64．鍵の応答） |
| | `close` | `session` |
| | `drop` | `cdm`．そのCDMの鍵とsessionを破棄する |
| | `stop` | なし．`<video>`を止めて空にする |
| 再生ページから | `state` | `time`，`rate`，`enough`，`duration`（秒） |
| | `ended`，`error` | なし |
| | `paused`，`resumed` | なし．browserが指示していない一時停止と再生の開始（3.8節） |
| | `needkey` | `data`（Base64．`webkitneedkey`の初期化データ） |
| | `reply` | `seq`，`ok` |
| | `message` | `session`，`data`（Base64．`webkitkeymessage`の内容） |
| | `keys` | `session`，`usable`（`webkitkeyadded`で真，`webkitkeyerror`で偽），`code`と`system`（偽の時の，`webkitkeyerror`の番号．記録だけに使う） |
| | `closed` | `session` |

## 4. 見つかっている穴の塞ぎ方

### 4.1 WebKitの接続先

Compassでは，区間の取得をWebKitが行う．Chromiumのネットワークを通らないので，拡張機能の遮断，Chromiumのプロキシの設定，Chromiumの接続先の検査が適用されない．改訂の前の設計は，browserがプレイリストのURLを検査してからWebKitに渡す形であった．この形が保証するのは，プレイリストに書かれたURLだけである．WebKitが実際に接続する先（転送先，名前解決の結果のアドレス，プレイリストのほかのタグが指す先）は保証しない．Chromium自身のHLSの実装が扱うタグにも，変数，別のプレイリスト，`EXT-X-SESSION-KEY`，`EXT-X-PART`，`EXT-X-PRELOAD-HINT`，`EXT-X-RENDITION-REPORT`がある（`media/formats/hls/tag_name.h` 159:30-78）．

接続先を限定する手段を，2.1節の確認2の結果で比べる．

| 手段 | 動かして確認した事 | 限定できる範囲 | 残る事 | 採否 |
| --- | --- | --- | --- | --- |
| プレイリストのURLをbrowserで検査し，WebKitが直接取得する（改訂の前の設計） | なし | プレイリストに書かれたURL | 転送先，接続の時のアドレス，未知のタグ | 採らない |
| content rule listで，WebKitのhttpとhttpsの読み込みを遮断する | 遮断すると，区間の要求が0件になった | WebKitからのhttpとhttpsの読み込み | URLの文字列での判定なので，接続の時のアドレスは検査できない | 全部を遮断する形で併用する |
| 区間のURLを独自のschemeに書き換え，scheme handlerにbrowserが区間を渡す | handlerに全部の区間の要求が届き，再生が進んだ．`skd`の鍵の要求も出た | WebKitはネットワークに接続しない | FairPlayで保護された区間を，この経路でWebKitが復号するかは未確認である | 採る |
| data storeのプロキシを，browserが持つCONNECTのプロキシに向ける | 区間の取得が，プロキシへの`CONNECT`になった | 接続のたびに，ホスト名と，browserが解決したアドレス | プロキシの実装（見込みで約250行）．拡張機能は遮断できない．Chromiumのプロキシの設定を通すには，上流への接続をChromiumのsocketで行う必要があり，その方法は読んでいない | 代わりの手段 |
| browserがループバックのHTTPサーバーになり，WebKitがそこから取得する | ループバックのHTTPからの再生は確認した．サーバーは作成していない | WebKitはループバックにだけ接続する | サーバーの実装．同じMacのほかのprocessからも届く．Compassの以前のbranchは，コードの量を理由にこの形を捨てている（`docs/design/webkit-player.md:23-30`） | 採らない |

採る形は次のとおりである．

```mermaid
sequenceDiagram
    participant R as renderer
    participant B as browser process
    participant N as Chromiumのネットワーク
    participant W as 再生ページ（WKWebView）
    R->>B: Load(data:のプレイリスト)
    B->>B: 構文を検査し，URLと範囲を表に入れ，プレイリストを再構成する
    B->>W: load（再構成したプレイリスト，世代）
    W->>B: scheme handlerに区間n
    B->>N: 表のn番目のURLを，表の範囲を付けて取得する
    N-->>B: 応答
    B-->>W: 区間のバイト列
```

1. browserは，`data:`のHLSプレイリストだけを受け取る．httpとhttpsのURLの直接の指定は拒否する．ページが`blob:`のURLを設定した時は，Chromiumがその中身をHLSと判定した後に，rendererがその中身を読み，`data:`のURLにしてbrowserに渡す．browserは`blob:`のURLを受け取らず，2からの検査は，どちらの渡し方でも同じである．読む方法の比較は，この節の最後に書く．
2. browserは，プレイリストを構文で検査する．受け入れるのは，区間を1本に並べたVODのメディアプレイリストだけで，使えるタグを列挙する．列挙に無いタグ，別のプレイリストへの参照，`skd:`以外の鍵のURLが1つでもあれば拒否し，理由を表示する．最初の列挙は，Compassの記録（fMP4，バイト範囲，SAMPLE-AES，`skd`）から，`EXTM3U`，`EXT-X-VERSION`，`EXT-X-TARGETDURATION`，`EXT-X-MEDIA-SEQUENCE`，`EXT-X-PLAYLIST-TYPE`（VODだけ），`EXT-X-INDEPENDENT-SEGMENTS`，`EXT-X-MAP`，`EXT-X-KEY`，`EXTINF`，`EXT-X-BYTERANGE`，`EXT-X-ENDLIST`とする．段階3の前半で記録したタグは，全部この列挙に入っていたので，列挙は変えていない．
3. 区間と初期化のURLは，httpsで，許可するホストの一覧にあり，既定のポートで，利用者情報を含まない物だけを受け入れる．IPアドレスの直接の指定は一覧に入らない．一覧にあるのは，段階3の前半で記録した`audio-ak.spotifycdn.com`だけである（`ararat_protected_media_sites.h`）．ホスト名は全体の一致で比べ，部分の一致やサブドメインは受け入れない．ページから受け取ったホストを自動で一覧に加える事はしない．Spotifyが別のホストを使う曲は，再生を拒否する．
4. browserは，検査した値だけから，WebKitに渡すプレイリストを再構成する．区間と初期化の区間を，元のURLとバイト範囲の組として，表に入れる．開始位置を省略した範囲は，同じURLの直前の区間の終わりから決め，決められない物は拒否する（Chromium自身の実装と同じ決まり．`media/formats/hls/media_playlist.cc` 159:404-423）．範囲の無い物は，資源の全体として表に入れる．WebKitに渡すプレイリストでは，表の1行を，`ararat-media:`のschemeと，世代と表の番号だけの1つのURLに置き換え，範囲は書かない．区間ごとに別のURLにすると，元のプレイリストの「直前の区間と同じ資源」の関係がWebKitの側で失われるので，範囲はbrowserだけが持つ．タグの順と，`EXT-X-KEY`の属性（`METHOD=NONE`を含む）は変えない．WebKitは元のURLを受け取らない．`skd:`の鍵のURLは，WebKitが鍵の要求に使うので，そのまま残す．
5. WebKitが`ararat-media:`のURLを要求すると，browserのscheme handlerが受ける．現在の世代の，表にある番号の，資源の全体の要求（`Range`が無いか，`bytes=0-`）だけに応える．要求はtaskごとに持つ．WebKitが`stopURLSchemeTask:`で取り消したtaskには，取得を止めて枠を返し，何も返さない．取り消しの後は，失敗の通知を含む全部の呼び出しが例外になり（`WKURLSchemeHandler.h:49-57`），browser processが終了する（2.1節）．同じ区間がもう一度要求された時は，新しいtaskとして取得する．
6. browserは，表のURLを，Chromiumのネットワークで取得する．文書のframeのURLLoaderFactory（`RenderFrameHost::CreateNetworkServiceDefaultFactory`．`content/public/browser/render_frame_host.h` 159:1004）を使う．factoryを選ぶだけでは，CORS，認証情報，転送の扱いは決まらないので（既定値は`kNoCors`，`kInclude`，`kFollow`．`services/network/public/cpp/resource_request.h` 159:232-236），要求を次の値に固定する．応答のヘッダーと本文は，サイトのrendererに返さない．

   | 項目 | 値 | 効き方 |
   | --- | --- | --- |
   | 方法と要求元 | GET．要求元は文書のorigin | ページが選べるのは，URLと範囲だけである |
   | CORS | `kCors` | CDNが文書のoriginに許可した応答だけを受け取る．許可が無ければ失敗にする |
   | 認証情報 | `kOmitBug_775438_Workaround` | Cookie，HTTPの認証，TLSのクライアント証明書を送らない．`kOmit`は，159では証明書を止めない（`services/network/url_loader_util.cc` 159:139-150） |
   | 名乗り | `User-Agent`は，文書と同じSafariの値．種類（`destination`）は`audio`，`resource_type`は`kMedia` | 文書のほかの通信と食い違わせない．拡張機能は，メディアの要求として扱う |
   | 転送 | `kError`．加えて，`SimpleURLLoader`への転送の通知を受けたら，取得を取り消す | 転送先に要求を出さない．サーバーの転送は前者が，拡張機能の転送は後者が止める．拡張機能の転送は，Chromiumのネットワークに届く前に作られるので，`kError`では止まらない（`extensions/browser/api/web_request/web_request_proxying_url_loader_factory.cc` 159:747-820） |
   | キャッシュ | `LOAD_DISABLE_CACHE` | 区間を，プロファイルのHTTPキャッシュから読まず，書かない（`net/base/load_flags_list.h` 159:41-44） |
   | 接続先 | `kURLLoadOptionBlockLocalRequest`と，`required_ip_address_space`に公開のアドレス空間 | 接続先が公開のアドレスでなければ，HTTPの要求を送る前に失敗にする．接続（TCPとTLS）までは行われる．プロキシを経由する接続は，どの設定（固定，PAC，システム，プロファイル，拡張機能）から来た物でも，アドレス空間が不明になるので，同じ所で失敗にする．この検査はChromiumの機能の切り替え（`LocalNetworkAccessChecks`）で外れる．外れている時は，要求が送られた後に応答を捨てるのでは遅いので，区間の取得を始めずに失敗にする（`services/network/local_network_access_checker.cc` 159:100-132，`services/network/public/cpp/ip_address_space_util.cc` 159:379-388，`net/url_request/url_request.h` 159:141-157） |
   | 応答 | 範囲のある行は，206で，`Content-Range`と長さが表の範囲と一致する物だけ．範囲の無い行は，200だけ | 範囲を無視した全体の応答と，長さの違う応答を，WebKitに渡さない．大きさの上限は4.5節 |
7. 再生ページには，`^https?://`を遮断するcontent rule listを付ける．付けられない時は，ページを読み込まない．ruleのコンパイルの結果は，既定の保存先（`~/Library/WebKit`）を使わず，一時ディレクトリに書き，コンパイルの直後に消す．1から6に誤りがあっても，WebKitが自分で接続しないようにするためである．navigationは全部止め，JavaScriptからの窓の作成を無効にする．再生ページには，サイトのスクリプトも内容も入らない．

この形で変わる事は次のとおりである．

| 穴 | 改訂の前 | 改訂の後 |
| --- | --- | --- |
| ページが任意のURLをWebKitに取得させる | プレイリストの行の検査 | WebKitは通信しない．browserが取得するのは，許可するホストのhttpsのURLだけで，認証情報を付けず，CORSで許可された応答だけを受け取る |
| 転送先，名前解決の結果，社内や手元のアドレス | 検査できない | 転送先には要求を出さない．名前解決と接続はChromiumが行い，接続先が公開のアドレスでなければ，HTTPの要求を送らない |
| 一覧の外の文書のrendererが要求する | browserが文書を検査する | 同じ．要求したframeがmain frameで，commitしたoriginが一覧のホストである事を検査する．rendererの申告は使わない |
| Chromiumのプロキシを通らない | プロキシを使うプロファイルでは再生しない | 設定には従うが，プロキシを経由する接続では区間を取得しない．プロキシの先の接続先を確認できないためである．プロキシを使うプロファイルでは，最初は再生できない |
| 拡張機能の遮断が適用されない | 塞げない | 拡張機能が遮断できる．`declarativeNetRequest`で区間のホストのメディアの要求を遮断すると，要求は1件も届かず，要素が`error`になった（段階2の検査） |
| Cookieとキャッシュ | Cookieを保存しない設定にする | ChromiumはCookieを送らず，HTTPキャッシュを使わない．WebKitはCDNと通信しない．永続のdata storeでのMediaCacheへの保存は未確認である（3.7節） |

HLSのBlobを読む場所は，次の4つを比べた．行数は，1つ目だけが実装の値で，残りは見積もりである．

| 読む場所 | 別のoriginのBlob | URLの取り消しと，読む間の競合 | 増える行 | 採否 |
| --- | --- | --- | --- | --- |
| rendererで，Chromium自身のHLS demuxerが使う読み取り（`HlsDataSourceProvider`）を使う | Blinkがその要素のために読み込んだ物だけを，同じ検査で読む | HLSと判定した直後に読む．その前に`revokeObjectURL`を呼ばれると失敗する．本物のWebKitも，`loadstart`の直後までに呼ばれると失敗するので，Safariで動くページは`loadedmetadata`より前に呼ばない | patchに3行，`ararat_protected_media_renderer.cc`に約80行 | 採る |
| Safariの層のスクリプトで`URL.createObjectURL`を包み，中身を保存する | ページが作成したBlobだけになる | 読み終わる前に要素が読み込みを始めるので，待つ処理が要る．ページから見える差が増える | 約60行．ほかに，browserへの受け渡し | 採らない |
| rendererで，URLをもう一度取得する（`WebAssociatedURLLoader`） | Blinkが検査する | 1つ目と同じ | 約70行．Chromiumにある読み取りを書き直す事になる | 採らない |
| browserが`BlobURLToken`からBlobを得る | browserが検査を書く必要がある．ほかのoriginのBlobに届く可能性がある | 読み込みの通知とURLの登録が別のMojoの経路なので，順が決まらない．取り消しでも失敗する | 約120行と，Blinkのpatch 1個 | 採らない |

rendererは信頼しないので，この読み取りは安全の検査ではない．browserは，受け取った`data:`のURLに2からの検査を行う．悪いrendererができる事は，自分で`data:`のURLを作成して渡す事と同じである．

この変更の前は，対象の文書でHLSのBlobが設定されると，Chromium自身のHLS demuxerが読み，許可するホストの一覧に無いホストにも区間を要求していた（変更の前のbrowser testで確認した）．変更の後は，一覧に無いホストには要求を出さない．

この形が成り立たないと分かるのは，段階3で，鍵は届くのに10秒を超えて音が続かず，記録の結果の番号が，区間の取得，鍵，世代の交替のどの失敗でもない場合である．その時は，表の「代わりの手段」に替える．代わりの手段では，WebKitが区間を直接取得し，browserのプロキシが，接続のたびにホスト名の一覧とアドレスを検査する．content rule listは，許可するホストだけを通す形に替える．この組み合わせで動かして確認したのは，区間の取得がプロキシを通る事だけである．替えた時は，7節の「段階3の前に満たす条件」を，その形で満たし直す．

### 4.2 非公開のAPIが無い時

音だけの設計は，非公開のAPIを使わない事を目標にする．使う公開のAPIは，`loadSimulatedRequest:responseHTMLString:`，`callAsyncJavaScript`，script message handler，`setURLSchemeHandler:forURLScheme:`，`WKContentRuleListStore`，`WKPreferences.inactiveSchedulingPolicy`，`dataStoreForIdentifier:`，`removeDataStoreForIdentifier:`，`fetchAllDataStoreIdentifiers:`である．どれもmacOS 14で使える．

画面に出さない窓で，非公開のAPIを使わずに，10分の再生が途切れずに続く事は確認した（2.1節，7節の「段階2の結果」）．素材は無音で，暗号化していない．タブを隠した時も続く．次の表の状態と，署名したアプリでの長時間の再生は，保留である．Compassは，画面の外の窓を`orderFrontRegardless`で出し，さらにocclusion detectionを無効にしている（`webkit_player_page.mm:52-72`，`:352-359`）．`WKPreferences.inactiveSchedulingPolicy`は，再生していないWebViewの扱いを決める設定で，App Nap，画面の遮蔽，スリープをまたぐ再生を保証する物ではない．

段階6で，Developer IDで署名したアプリを使い，次の状態を確認する．

| 状態 | 確認する事 |
| --- | --- |
| 窓が非表示，別のSpace，ほかのアプリが前面 | 実際の音，WebKitの時刻，状態の通知の最大の間隔 |
| App Napの対象になる状態，画面のロック | 音の継続と，次の曲への移行 |
| 外部ディスプレイの切断 | 窓の状態，音声の出力先の変更，意図しない停止 |
| 1分のスリープと復帰 | 復帰の後の実際の再生の状態，時刻の一致，意図しない再開の有無 |
| 曲送りの途中，鍵の要求の途中 | 前の曲の音と応答が残らない事 |

音が止まる状態があった時は，次の順に構成を替える．画面の外の窓を出す構成，その上で`_setWindowOcclusionDetectionEnabled:`を使う構成である．後者では，`respondsToSelector:`で確認し，無ければ再生ページを作成しない．対象の判定には，再生ページを作成できるかをbrowserの起動時に1回確認した結果を含める．作成できないMacでは，Safariを名乗らず，Widevineも外さない．サイトの動作は今と同じになり，設定の画面に利用できないと表示する．

Compassは，再生ページを作成できなくてもSafariを名乗り，Widevineを外す．Araratは，再生できない時にサイトの動作を変えない．

### 4.3 端末の識別が残る

FairPlayの端末の識別は，プロファイルごとのWebKitのdata storeに残る見込みである．消し方は3.7節に書いた．加えて次のようにする．

- この再生を一度も使わないプロファイルには，data storeを作成しない．
- 使い捨てのVMでの`media-store`の検査を除き，検査には非永続のdata storeだけを使う．
- 利用者がプロファイルかユーザーデータのディレクトリを手で消した場合，WebKitのdata storeはライブラリに残る．Araratが自動で消す事はなく，設定の「再生用のデータを全部消す」操作（3.7節）で消せる．アプリを消した場合は残るので，設定の説明に，残る場所を書く．
- 別のMacへの移行やバックアップからの復元で，ボリュームのUUID，inode，作成時刻のいずれかが変わると，復元した所有の記録とディレクトリの同一性が一致しない．Araratは次の再生で新しいUUIDを使う．元のMacに残ったdata storeも，移行先や復元先に複製された古いdata storeも，新しいプロファイルの削除や閲覧データの消去では消えない．「再生用のデータを全部消す」の対象は，操作したMacで同じアプリから見えるdata storeに限られる．バックアップ内のデータは残る．

端末の識別がdata storeの削除で消えるかは未確認である（2.2節）．

### 4.4 記録に鍵の応答が出る

Compassは，`--v=1`の時，browserと再生ページの間のメッセージを全文で記録する（`webkit_player_page.mm:418`，`:439-440`）．鍵の要求と鍵の応答が入る．再生ページのエラーの文字列も，rendererでそのまま記録する（`webkit_mse_relay.cc:107-111`，`webkit_url_demuxer.cc:252-256`）．

Araratは，次の4つをまとめて制限する．再生ページとのメッセージ，再生ページの例外，エラーの文字列，区間の取得の結果である．記録するのは，操作の名前，結果の番号，バイト数，世代の番号だけにする．再生ページのエラーの文字列は，browserで捨て，rendererには失敗した事だけを渡す．実装は，Chromiumの記録（標準エラーと`--vmodule`）には何も書かない．段階3のために，起動の引数で機能`AraratProtectedMediaRecord`を加えた時だけ，ユーザーデータのディレクトリの`protected-media-record.txt`に，決めてある語，数値，真偽値と，利用者によらず同じ区間のホスト名だけを書く（`ararat_protected_media_record.cc`．ページが渡した文字列は，rendererで語の表（`ararat_protected_media_sites.cc`）の番号に変え，表に無い物は`other`にするので，browserには文字列が届かない．行の一覧は7節の「記録に入る物」）．その引数が無い起動では，記録する部分を作成しない．URL，初期化データ，鍵の要求，鍵の応答，プレイリストの内容は，どの詳細度の記録にも出さない．

Chromiumは，読み込みの時に，元のURLの先頭の約1,000バイトをMediaLogに入れる（`web_media_player_impl.cc` 159:944，`media/base/media_log_events.cc` 159:13-19）．`data:`のプレイリストでは，先頭の区間のURLが入る場合がある．これは，全部のサイトのメディアのURLに対するChromiumの今の動作であり，この設計が加える物ではない．メモリの中の記録（`chrome://media-internals`とDevToolsのMediaの画面）で，ディスクへの保存は確認していない．patchを増やさないために，変更しない．段階2の検査で，検査用の識別の文字列がAraratの記録に出ない事を確認する時，MediaLogは対象から外し，この理由を検査に書く．DCHECKが有効なbuildは，同じURLを`DVLOG`にも渡す（`web_media_player_impl.cc` 159:749）．配布するbuildはDCHECKが無効なので出ない．段階2の検査は，DCHECKが無効なbuildで行う．

FairPlayの鍵と復号した内容は，Araratのprocessを通らない．鍵の応答と暗号化された区間はbrowser processのメモリを通過し，Araratは保存しない．永続のdata storeでWebKitが区間をMediaCacheに保存するかは未確認である（3.7節）．

### 4.5 悪いページが大きいデータや多くの要求を送る

rendererは信頼しない．Blinkの上限（`media/base/limits.h` 159:67-75）はrendererの中の検査なので，browserで同じ値を検査する．Mojoのバイト配列は可変長で，browserのメソッドに届いた時には受信のメモリは確保済みである．そのため，件数と合計のバイト数にも上限を置き，要求を受理した時に枠を確保する．

| 対象 | 上限 | 超えた時 |
| --- | --- | --- |
| プレイリストの`data:`のURL．Blobのプレイリストは，Base64の`data:`のURLに変えた後の長さ | 1 MiB | 読み込みを拒否する．rendererは，Blobの中身が1 MiBを超えた所で読むのをやめる |
| プレイリストの区間の数 | 4,096 | 読み込みを拒否する |
| 初期化データ（Safariの層が包んだ後の全体．中に入る証明書を含む） | 64 KiB | sessionの作成を拒否する |
| 鍵の応答 | 64 KiB | `update`を拒否する |
| サーバーの証明書の設定 | 受け付けない | `NotSupportedError`で返す．`skd`の要求では使わない |
| sessionのid | browserが付けるので，再生ページからは受け取らない（3.10節） | 知らないidは捨てる |
| 文書ごとのCDM | 32 | 作成を拒否する |
| CDMごとの開いているsession | 64 | `QuotaExceededError`で拒否する |
| 文書ごとの，返事を待つ要求（シーク，CDMの要求，区間の取得の合計） | 64件，かつ合計16 MiB．区間の取得は，取得を始める前に，表の範囲の長さ（範囲の無い行は4 MiB）で枠を取る | 新しい要求を失敗で返す．待っている要求は変えない |
| 区間1つ（表の範囲の長さ．範囲の無い行は，受信した長さ） | 4 MiB．`SimpleURLLoader`が受信の途中で打ち切れる上限（5 MiB）に収める（`services/network/public/cpp/simple_url_loader.h` 159:109-110） | 範囲が超えるプレイリストは，読み込みを拒否する．受信が超えた時は，取得を止め，失敗にする |
| 再生ページの読み込みの前に待たせるメッセージ（現在の世代の分だけ） | 64件，かつ合計2 MiB | 再生ページを破棄し，エラーにする |
| 再生ページから戻るメッセージ1つ | 256 KiB | 捨てて，再生ページを破棄する |
| 文書ごとの再生ページ | 1 | 共有する |
| 再生ページの再作成 | 1分に3回 | その文書では作成しない．理由を表示する |
| 返事の無い要求 | 15秒．区間の取得は，全体で9秒 | 失敗で返す |
| 鍵が使える状態にならない鍵の要求 | 要求ごとに15秒 | プレイヤーをエラーにする |
| 再生ページの準備 | 15秒 | 再生ページを破棄し，エラーにする |

上限を超えた要求と，時間切れの要求は，失敗である事が分かる結果で返す．CDM，プレイヤー，再生ページの破棄の時は，未完了の応答を1回だけ失敗で終了する．WebKitが取り消したscheme taskだけは，何も返さずに終える（4.1節の5）．バイト数は，Base64に変える前の値で数え，変えた後の値が上限の4/3倍に収まる事を前提にする．

Compassにはこれらの上限が無い．CDMの数の32と，sessionの数の64は見積もりである．MediaKeysの回収は遅れるので，Spotifyが曲ごとにMediaKeysを作成する場合，使い終わったCDMが残る．段階3と段階6で，CDMとsessionの数を記録し，値を決める．

## 5. Safariを名乗る範囲

### 5.1 対象の文書と，User-Agentが届く範囲

対象は，`https://open.spotify.com`をcommitしたトップレベルの文書である．browserが，現在の文書のorigin，設定，プロファイル，再生ページを作成できるかで判定する．User-Agentの文字列は，権限の判定に使わない．CDMとプレイヤーの作成，Safariの層の実行，鍵の方式の差し替え，`skd`の認識は，同じ判定を使う．

「一覧の外に，SafariのUser-Agentを送らない」は，トップレベルとiframeのnavigationの要求に適用する．対象の文書が出すsubresourceと`fetch`，その文書のdedicated workerの要求は，宛先が一覧の外でも，文書と同じ値（Safari）で送る．文書が名乗る値と，その文書の通信が名乗る値を食い違わせないためである．

User-Agentの上書きが届く範囲は，場面ごとに違う．

| 場面 | ソースから分かる事 | 設計 |
| --- | --- | --- |
| 一覧のホストへの，アドレスバーやリンクからのnavigation | 開始時に上書きを設定でき，最初の要求からSafariのヘッダーが付く（`content/browser/renderer_host/navigation_request.cc` 159:11544-11573） | 開始時に上書きを付ける |
| 一覧の外から，転送で一覧のホストに着く | 最初の要求は通常のUser-Agentで送られている．上書きは開始時にしか設定できない（`content/public/browser/navigation_handle.h:732-734`） | commitしたURLが一覧のホストで，上書きが付いていなければ，上書きを付けて1回読み込み直す．GETのnavigationだけで行い，POSTは再送しない．POSTのままの転送（307，308）は，通常のUser-AgentのPOSTとして1回だけ届き，その文書は対象にならない．読み込み直しと，下の行の新しいnavigationは，始める前に同じframeが別のnavigationを始めていたら，行わない |
| 一覧のホストから，転送でログインのホストなど一覧の外に着く | 開始時の上書きが，転送先への要求にも使われる（`navigation_request.cc` 159:6974-6980） | 転送先が一覧の外の時は，その転送を止め，上書きなしで，転送先へのnavigationを新しく開始する．転送の後の要求がGETになる場合（GETの転送と，POSTの301，302，303）だけで行う．POSTのままの転送（307，308．`net/url_request/redirect_info.cc` 159:29-34）は，止めるだけで，再送しない．転送の途中で上書きを外す事はできないためである（`content/public/browser/navigation_handle.h` 159:732-734）．利用者には，その移動が起きなかったように見える |
| ページから別のoriginへの`fetch`とsubresource | 発行元のframeのUser-Agentが使われる（`third_party/blink/renderer/core/loader/frame_fetch_context.cc` 159:420，`:1258`） | 変えない．Spotifyのページの通信は，全部Safariを名乗る |
| 同じサイトのiframe | 同じprocessのframeは，main frameと同じくSafariを名乗る（`content/renderer/render_frame_impl.cc:5068-5084`） | Safariの層は入れない．対象はトップレベルの文書だけである．navigationのヘッダーは，一覧のホストのiframeだけSafariにする．JavaScriptから見える値と，そのframeのsubresourceは，main frameの値のままである |
| 別サイトのiframe | JavaScriptから見えるUser-Agentは変わらない．navigationのHTTPのヘッダーは，何もしなければ，main frameの値（Safari）を引き継ぐ（`content/browser/renderer_host/navigator.cc` 159:1387） | Safariの層は入れない．鍵の方式も変えない．navigationの開始の時に上書きを外し，Chromiumのヘッダーで送る．iframeの転送も，main frameと同じthrottleで止めて新しく開始する |
| Dedicated Worker | 作成元のUser-Agentを引き継ぐ（`third_party/blink/renderer/core/workers/dedicated_worker.cc` 159:551-552） | 変えない |
| Shared WorkerとService Worker | workerの作成の時に，browserの通常のUser-Agentが渡される（`content/browser/worker_host/shared_worker_host.cc` 159:483-488，`content/browser/service_worker/service_worker_version.cc` 159:2895-2897） | 変えない．ページはSafari，workerはChromiumを名乗る食い違いが残る．Compassも同じである |
| back/forward cacheからの復帰 | 文書は作り直されず，要求も出ない | 上書きを変えず，読み込み直さない．対象の文書は，対象のまま戻る |
| 対象の文書が作成した`blob:`の文書 | originは対象の文書と同じだが，サーバーへの要求は無い | 対象にしない．判定はcommitしたURLとoriginの両方で行う．読み込み直すと，元の文書と一緒に`blob:`が消えていて，エラーになる |
| タブの復元 | 履歴の「上書きした」印は保存されるが，上書きの文字列は保存されない．印だけが残ると，Chromiumは通常のUser-Agentを送りながら，Client Hintsを付けない | 復元の時に印を外す．前に保存した履歴も，読み込みの時に外れる |
| HTTPのキャッシュ，Cache Storage | User-Agentを変えても，前の応答が無効になるとは限らない | 自動では消さない．段階3で，Spotifyを使った事があるプロファイルでも確認する |
| ほかのサイトに埋め込まれたSpotify | main frameが一覧のホストでない | 変えない |

| 範囲 | 設計 | 理由 |
| --- | --- | --- |
| ドメイン | `open.spotify.com`だけ．httpsだけ | Compassは`spotify.com`全部である．狭くする理由は，ログインのページの行に書く |
| パス | 区別しない | プレイヤーは1つのページの中で画面を切り替えるので，パスで分けても効果が無い |
| ログインのページ | `accounts.spotify.com`は名乗らない | 不正の検出が最も強い所で，User-AgentだけがSafariでほかの特徴がChromiumという食い違いを見せないため．代わりに，ログインとプレイヤーでUser-Agentが変わり，上の表の転送の扱いが必要になる |

ログインのページを外す設計は，Compassが確認した構成と違う．Spotifyが，別のブラウザとして来たsessionを拒否する場合は，段階3で分かる．その時は`spotify.com`全部に広げるかを，ownerが決める．段階1の検査用のホストと段階3で，次の場合を分けて確認する．ログイン済み，初回のログイン，外部のリンクからの到着，両方向の転送，Service Workerの登録済み，設定を有効にする前のキャッシュ，戻ると進むである．

鍵の方式の差し替えは，Compassと違い，使う時ごとに文書の判定を見る．Chromiumは，鍵の方式の一覧を持つ`KeySystemsImpl`をRenderFrameごとに1つ作成して保持し（`content/renderer/media/media_factory.cc` 159:804-812），登録したcallbackで更新を受け続ける（`media/base/key_systems_impl.cc` 159:249-255，`:333-345`）．Araratは，このcallbackに渡る鍵の方式を1つずつ包み，`IsSupportedKeySystem`だけを変える．Chromiumの鍵の方式（Widevine）は対象の文書の中で偽を返し，加えた`com.apple.fps`は対象の文書の中だけで真を返す．判定は文書のtokenごとに1回だけbrowserに尋ねて覚えるので，1つの文書の中では変わらない．同じRenderFrameが一覧の外の文書に使われると，次の問い合わせから元に戻る．ページが初期化データの種類として渡す`skd`は，呼んだスクリプトのcontext（V8のincumbent context．Promiseのcallbackの中でも，callbackを登録したスクリプトの物になる）と，sessionのcontextが，どちらも対象の文書のmain worldである時だけ認識する．ほかの文書，同じoriginの親子のframeの間の呼び出し，拡張機能のisolated worldでは，Chromiumが知らない種類と同じ所で，同じ文で拒否される．commitのたびに更新をもう一度流す形（改訂の前の設計）にしなかったのは，流す時刻とページの最初の問い合わせの順に依存し，流すために最後の更新を複製して保持する必要があるためである．

Compassは，Safariのページで，Blinkの`AudioVideoTracks`をprocess全体で有効にする（`media/webkit/renderer/safari_page.cc:42-48`）．同じprocessには，同じサイトのほかのホスト（`accounts.spotify.com`など）の文書も入るので，一覧の外の文書の動作が変わる．Araratは有効にしない．Spotifyの再生に必要と分かった時は，ownerがSafariを名乗る範囲を決める時に，合わせて扱う．

### 5.2 `safari_page.js`の行ごとの扱い

「必要」は，Compassの記録か，1.2節の経路から，Spotifyの再生に使われると分かる項目である．「不要」は，コードから，Spotifyの経路で実行されないと分かる項目である．「不明」は，Spotifyのページが見るかどうかを，接続せずに判断できない項目である．「書き直す」は，鍵のsessionが`skd`だけである事と，3.6節の決まりに合わせて変える項目である．

| 行 | 内容 | 扱い | 理由 |
| --- | --- | --- | --- |
| 26-29 | 冒頭と，元の関数の保持 | 必要 | 後の行が使う |
| 31-38 | `navigator.vendor`をAppleの値にする | 不明．入れる | NetflixとPrime Video用と書かれている．Spotifyが見るかは分からない |
| 39-41 | `window.chrome`を消す | 不明．入れる | 同上．消すと，`window.chrome`を使うページ内の処理に影響する可能性がある |
| 43-49，418-539 | `ManagedMediaSource`を加える | 不明．入れる | discovery+用と書かれている．Compassが確認した構成では存在し，SpotifyはHLSの経路を選んだ．本物のSafariにも存在する（2.1節） |
| 51-72 | discovery+とPrime Videoが保存した値を消す | 不要．削る | ホスト名で分岐し，Spotifyは対象でない |
| 74-92 | `getStartDate()`，`fastSeek()` | 不明．入れる | Prime Video用と書かれている．本物のSafariには存在する |
| 94-100 | 旧式のEMEの入口と，`requestMediaKeySystemAccess`の保持 | 必要 | Spotifyは`WebKitMediaKeys`だけを使う（commit 5e4182ce） |
| 101 | `setMediaKeys`の保持 | 不要．削る | 3.6節の決まり7で呼ばなくなる |
| 103-110 | 内部で要求するMediaKeysの構成 | 書き直す | 鍵のsessionは`skd`の音だけなので，初期化データは`skd`だけ，音声はAACだけ，映像は指定しない構成にする |
| 112-115 | `createSession`が受け付ける型 | 必要 | ページが`createSession`と`isTypeSupported`に渡す |
| 117-157 | 鍵の方式の判定，イベントの属性，バイト列の補助 | 必要 | 旧式のsessionとイベントが使う |
| 159-163 | 初期化データの種類の記録（`needKeyTypes`，`keyOf`） | 削る．387行の参照も一緒に削る | 定義だけを削ると，`forwardNeedKey`が387行で例外になり，`webkitneedkey`が1度も届かない．種類は`skd`だけなので，記録が不要である |
| 165-187 | `createSession`のデータをAppleのサンプルの形式で解析する処理 | 削る．269行の参照も一緒に削る | `skd`の要求では使わない．MSEのサイト用である |
| 189-234 | `WebKitMediaKeyError`，`WebKitMediaKeySession` | 必要 | 鍵の要求と応答の中継 |
| 236-257 | `skd`の要求を包む | 必要．鍵の要求の番号を加える | browserが開く形式（元は`webkit_player.html:80-97`）．番号は3.6節の決まり8 |
| 258-262 | 最後の`encrypted`の種類（ページ全体で1つの変数） | 削る | 下の2行の書き直しで不要になる |
| 264-318 | sessionの作成 | 書き直す | 265-271行を，常に`skd`として包む形にする．答える鍵の要求の番号を，内部のMediaKeysを待つ前に決める．証明書を設定する分岐（285-287行）を削る |
| 320-349 | `WebKitMediaKeys` | 必要 | ページが直接呼ぶ |
| 351-373 | `webkitKeys`，`webkitSetMediaKeys` | 書き直す | 369-371行の，Blinkの`setMediaKeys`の呼び出しを削る（3.6節の決まり7） |
| 374-390 | `encrypted`を`webkitneedkey`に変える | 書き直す | 387-388行を削り，種類が`skd`のイベントだけを変える．初期化データから番号を外して覚える．Chromium自身が出したイベントだけを変える条件は残す |
| 391-411 | 文書の外の要素にもlistenerを付ける | 必要 | Spotifyのために加えた部分である（commit 5e4182ce） |
| 413-416 | 3つのクラスを`window`に公開する | 必要 | ページが存在を確認する |

再生ページの側も，同じ理由で直す．CompassのCDMは，URLの再生でも`cdm.init`で標準のEMEのMediaKeysを作成する（`webkit_cdm.cc:110-118`，`webkit_player.html:237-250`）．Araratの再生ページは，`cdm.init`，`cdm.attach`，`cdm.cert`と，標準のsessionの`cdm.create`を持たない．持つのは，旧式のsessionの作成，`cdm.update`，`cdm.close`，CDMの破棄の4つである．

最初の実装には，「必要」「書き直す」「不明」を入れる．段階7で「不明」を1つずつ外し，再生が変わらない項目を削除する．

### 5.3 本物のWebKitとCompassとの差（2026-12-28）

段階3の1回目と2回目の前半では，どちらも，`data:`のHLSではなく`blob:`のURLが設定された．2回の記録からは中身が決まらず，3回目の記録で，HLSのプレイリストのBlobだと分かった（5.4節）．1回目の後に，対象の文書がページに見せる値を，同じMacのWebKit（macOS 27.2のWKWebView）と比べた．AraratとWebKitの列は，手元の偽のページで152項目を読んだ結果である．Compassの列は，commit 647cb87eのコードを読んだ結果で，動かしていない．Safariのアプリそのものでは計測していない．「直した」と書いた項目は，直した後にもう一度読み，WebKitと同じ答えになった事を確認した．Araratの起動の形は，段階3と同じ（2つの機能，`--use-mock-keychain`，空の`CFFIXED_USER_HOME`）である．

| 見せる物 | WebKit | Ararat | Compass | hlsの選択を外しうるか |
| --- | --- | --- | --- | --- |
| `requestMediaKeySystemAccess('com.apple.fps')`で，初期化データが`cenc`だけか`sinf`だけ | 受け付ける | 拒否した．WebKitと同じに直した | 受け付ける | 外しうる．FairPlayが使えないと判断される |
| 同じ問い合わせに，映像（AVC）を加えた物 | 受け付ける | 拒否した．WebKitと同じに直した | 受け付ける | 外しうる．同上 |
| 同じ問い合わせで，初期化データの種類を書かない物 | 拒否する | 受け付ける | 受け付ける（同じChromiumの処理） | 外しにくい．受け付ける側の差である |
| 同じ問い合わせで，`contentType`がHLSの物 | 受け付ける | 拒否する | 拒否する見込み（Chromiumのコンテナの判定は変えていない） | 不明．Compassと同じなので優先度は低い |
| `mediaCapabilities.decodingInfo`に`com.apple.fps`を付けた物 | `supported`は真 | 音の`skd`は真，`sinf`は偽だった（1行目の修正で真になる） | 映像も受け付けるpatchがある（`patches/third_party-blink-renderer-modules-media_capabilities-media_capabilities.cc.patch`） | 音では外しにくい．記録で見る |
| `com.widevine.alpha`，`com.microsoft.playready` | 拒否する | 拒否する | 拒否する | 差は無い |
| `WebKitMediaKeys`の作成（`com.apple.fps`，`.1_0`，`.2_0`，`.3_0`） | 作成できる | 作成できる．文字列にすると`[object Object]`になる | 同じclassなので`[object Object]`になる | 外しにくい |
| `WebKitMediaKeys.isTypeSupported` | HLS，MP4，`audio/mpeg`に真 | `audio/mpeg`だけ偽 | `audio/mpeg`だけ偽（`safari_page.js:112-115`） | 外しにくい |
| `canPlayType`のHLS | `maybe`，コーデック付きは`probably` | 同じ | Chromiumの値のまま | 差は無い |
| `MediaSource`と`ManagedMediaSource`の`isTypeSupported` | AAC，AVCに真．FLACとOpusのMP4に偽，E-AC-3に真 | AAC，AVCに真．FLACとOpusのMP4に真，E-AC-3に偽 | FLACとOpusはChromiumの値のまま．E-AC-3は，OSが対応すれば真（`patches/media-media_options.gni.patch`） | FLACは不明．真なので，MSEでのFLACを選ぶ理由になりうるが，Compassも同じである |
| `HTMLMediaElement.audioTracks`，`videoTracks` | ある | 無い | ある（`safari_page.cc:42-48`） | 外しうる．根拠は無い．5.1節の理由で，ownerが決める |
| User-Agent，`navigator.vendor`，`platform`，`window.chrome` | Safariの値，`chrome`は無い | 同じ | 同じ | 差は無い |
| `navigator.userAgentData` | 無い | ある（ブランドは空） | ある（同じChromiumの処理） | 不明．Compassと同じなので優先度は低い |
| `Sec-CH-UA`のヘッダー | 送らない | 送らない（browser testで確認） | 送らない | 差は無い |
| `navigator.connection`，`keyboard`，`bluetooth`，`usb`，`getBattery`，`deviceMemory` | 無い | ある | ある（消す処理が無い） | 不明．同上 |
| `webkitShowPlaybackTargetPicker`，`WebKitPlaybackTargetAvailabilityEvent`，`GestureEvent`，`webkitSupportsPresentationMode` | ある | 無い | 無い（加える処理が無い） | 不明．同上 |

どの文書で働くかは，次のとおりであった．

| 場所 | User-Agent | Safariの層，`WebKitMediaKeys`，`ManagedMediaSource`，`com.apple.fps` |
| --- | --- | --- |
| `https://open.spotify.com`のトップの文書 | Safari | 働く |
| その中の，`open.spotify.com`と`accounts.spotify.com`のiframe | Safari | 働かない．`navigator.vendor`は`Google Inc.`で，`com.apple.fps`は拒否する．Widevineは，同じoriginのiframeでは使え，`accounts.spotify.com`のiframeでは，`allow`の指定が無いので`SecurityError`になる |
| その中の，別サイトのiframe | Chromium | 働かない |
| その文書のdedicated worker | Safari | 働かない（workerに`<video>`とEMEは無い） |
| 一覧の外のトップの文書 | Chromium | 働かない |

DevToolsの接続の前後で，152項目の値は変わらなかった．`--use-mock-keychain`は，ChromiumのCookieなどの暗号化の鍵だけを変え，WebKitには渡らない．空の`CFFIXED_USER_HOME`でも，非永続のdata storeのWKWebViewは動き，段階2の再生の検査も通る．永続のdata storeとの組み合わせは確認していない（2.1節の6）．

Compassとの差のうち，ページから見える物を，扱いと一緒に並べる．どれが方式の選択に関わるかは，5.4節で比べる．

1回目の後は，1行目の差が原因だと考えて直した．この見立ては外れた．2回目の記録では，直した後も`blob:`が設定され，`key-system`の行は0件だった．Spotifyのページは`com.apple.fps`を標準のEMEで尋ねず，旧式の`WebKitMediaKeys`を使ったので，この差はページの動きに関わっていない．1回目の記録にはページの問い合わせの行が無く，見立てを確認できないまま原因の候補の1番にしていた．直した内容は，本物のWebKitと同じ答えなので残す．

| 順 | 差 | 扱い |
| --- | --- | --- |
| 1 | `com.apple.fps`の問い合わせで，`cenc`か`sinf`だけの物と，映像を含む物を，Araratだけが拒否した | 直した．WebKitとCompassの両方と違い，拒否の側の差だからである．Spotifyは，2回目の記録ではこの形で尋ねていない |
| 2 | `AudioVideoTracks`を，Compassは有効にし，Araratは有効にしない | 直さない．5.1節の理由で，ownerが決める |
| 3 | Safariを名乗る範囲が，Compassは`spotify.com`全部，Araratは`open.spotify.com`だけである．ログインの画面をChromiumとして使った後に，プレイヤーをSafariとして使う | 直さない．ownerが決めた範囲である |
| 4 | 同じprocessのiframeに，CompassはSafariの層を入れ，Araratは入れない | 直さない．iframeの再生は`frame-source`の行で分かる |
| 5 | `MediaKeys.setServerCertificate`を，Compassは受け付け，Araratは偽を返す | 直さない．使ったかは`certificate`の行で分かる |
| 6 | `mediaCapabilities.decodingInfo`の，映像を含むFairPlayの問い合わせ | 直さない．`decoding-info`の行で分かる |
| 7 | E-AC-3とAC-3を，Compassは受け付け，Araratは拒否する | 直さない．Spotifyの音の形式ではない．`type-supported`の行で分かる |
| 8 | Prime Videoとdiscovery+が保存した値を消す処理，内部のMediaKeysの構成，Blinkの`setMediaKeys`の呼び出し | 直さない．方式の選択の前に，Spotifyのページからは見えない |

記録に無い事が2つ残る．ページがこのほかの値（`userAgentData`など）を読んだ事と，サーバーが方式を決めている事は，記録からは分からない．

### 5.4 `blob:`の中身の切り分け（2026-12-28）

答えは，HLSのプレイリストの入ったBlobである．3回目の記録（2026-12-28）に，再生ボタンを押した約0.4秒後の行として，`plays blob application/vnd.apple.mpegurl`と`blob-is-playlist yes`が出た．2回の操作で同じだった．`element-error`が無く`source-error`が出たので，渡し方は`<source>`である．下の表で有力とした形と一致し，MSEを用意したままほかの物を待つ可能性は無くなった．形の詳細は，7節の「前半の結果」に書いた．

以下は，3回目の記録の前に，Spotifyに接続せず，手元の偽のページと，公開されているコードだけで調べた内容である．

2回目の記録では，再生ボタンを押した約0.4秒後に，次の4行がこの順で出て，その後は何も出なかった．2回の操作で同じだった．

```text
can-play probably audio/mp4 mp4a.40.2
webkit-keys made com.apple.fps.1_0
source blob while-playing=0
create-keys made com.apple.fps
```

同じ順でAPIを呼ぶ偽のページを18種類作成し，2回目と同じ版のAraratの部品（browser test）と，本物のWebKit（macOS 27.2のWKWebView）で，8秒ずつ動かした．「行が一致」は，4行が同じ順で出て，ほかの行（`element-error`，`source-buffer`など）が出ない事を表す．Araratの列は，HLSのBlobを読む変更の前の値である．変更の後は，型の付いた`<source>`と`src`のどちらで渡しても再生できる事を，browser testで確認した．

| 偽のページ | 行が一致 | Araratの要素 | 本物のWebKitの要素 |
| --- | --- | --- | --- |
| HLSのBlobを，`<source type="application/x-mpegURL">`で渡す | する | `<source>`で`error`．`readyState` 0，`networkState` 3，`error`は`null` | メタデータを読み，`webkitneedkey`が発火する |
| 同じBlobを，`type`の無い`<source>`で渡す | する | 同上 | `<source>`で`error`．再生できない |
| 同じBlobを，`setAttribute('src', …)`で渡す | する | `error`の`code`が4 | `error`の`code`が4 |
| 同じBlobを，`src`に代入する | しない（`element-error 4`が出る） | 同上 | 同上 |
| 同じBlobを，`srcObject`に渡す | しない（`source`の行が出ない） | `TypeError` | メタデータを読み，`webkitneedkey`が発火する |
| `MediaSource`．`sourceopen`の後にSourceBufferを加える | しない（`source-buffer`が出る） | `sourceopen`が届く | 同じ |
| `MediaSource`か`ManagedMediaSource`．`sourceopen`の後に何もしない | する | `sourceopen`が届く．`readyState` 0，`networkState` 2 | `ManagedMediaSource`は，`disableRemotePlayback`が真か，AirPlay用の別の`<source>`がある時だけ`sourceopen`が届く |
| 暗号化していないMP4のBlobを，`src`に代入する | する | 再生できる | 再生できる |
| workerの`MediaSourceHandle` | しない（順が変わる） | `sourceopen`がworkerに届く | 同じ |
| `data:`のHLSを，`src`に代入する | しない（`source hls-data`になる） | `webkitneedkey`が発火する | 同じ |

行が一致する形は複数あり，2回目の記録だけでは1つに決まらない．分かる事は次のとおりである．

- 確かな事．`element-error`も`play called`も出ない事は，`<source>`で渡したHLSのBlobをAraratが読めなかった時の動作と一致する．`<source>`の失敗は`<source>`の`error`イベントになり，要素の`error`は`null`のままなので，2回目の時の記録には出なかった．
- 確かな事．`ManagedMediaSource`で`sourceopen`が来ない事は，原因ではない．Araratの`ManagedMediaSource`では，`disableRemotePlayback`が無くても`sourceopen`が届く．
- 推測．有力なのは，HLSのプレイリストのBlobを`<source>`で渡す形である．WebKitが`blob:`のHLSを再生できるのは，型の付いた`<source>`か`srcObject`の時だけで，Safari向けのページは前者を選ぶと考えられる．MSEのプレイヤーが普通は行う`isTypeSupported`と`addSourceBuffer`の行が0件だった事とも合う．
- 3回目の記録で確定した．上の推測のとおりだった．

ページの読み込みの時の`can-play probably other`は，型が`audio/mp3`か`audio/x-mp3`だったと考えられる．記録の語に無く，コーデックの指定が無くても`probably`になる音の型は，Chromiumではこの2つだけだった．本物のWebKitは，コーデックの指定が無い型には`maybe`と答える．CompassもChromiumの値のままなので，`data:`と`blob:`の選択には関わらない見込みである．

次に，Spotifyが最近`blob:`に変えたのか（A），Araratの見せ方がCompassと違うので`blob:`を選んだのか（B）を，公開されているコードで比べた．`data:`のHLSを受け取ったという公開の記録は2つある．Compass（2026-12-01，commit 5e4182ce）と，Ardia（2026-11-14，commit 6069ff66）である．OpenArch（MIT，commit e9041a33）は，Ardiaのスクリプトを元にしていて，ログインした再生は確認していないと書いているので，3つ目の記録には数えない．Ardia，OpenArchのコードは読んだだけで，写していない．

| ページから見える物 | Compass（`data:`） | Ardia（`data:`） | OpenArch（未確認） | Ararat（`blob:`） | (B)の原因になりうるか |
| --- | --- | --- | --- | --- | --- |
| User-Agent | Safari | Chromium | Chromium | Safari | 低い．どちらでも`data:`だった |
| 鍵のAPI | 旧式の`WebKitMediaKeys`と，標準の`com.apple.fps` | 標準の`com.apple.fps.1_0`だけ | Ardiaと同じ | Compassと同じ | 低い．どちらでも`data:`だった |
| Safariを名乗る範囲 | `spotify.com`全部と，その中のiframe | 無し | 無し | `open.spotify.com`だけ | 低い．Ardiaは名乗らずに`data:`だった |
| `audioTracks`，`videoTracks` | ある | 加える処理は無い | 加える処理は無い | 無い | 低い．Ardiaは無しで`data:`だった |
| `setServerCertificate` | 受け付ける | 受け付ける | 受け付ける | 偽を返す | 低い．Spotifyは，2回目の記録では呼んでいない |
| `webkitSetMediaKeys`の後の`video.mediaKeys` | MediaKeysが入る | 標準の`setMediaKeys`で入る | 同じ | `null`のまま | 低い．2回目の記録では，`source blob`が`create-keys`より先である |
| E-AC-3とAC-3の対応 | OSが対応すれば真 | Chromiumの値 | Chromiumの値 | 偽 | 低い．Spotifyは尋ねていない |
| Global Privacy Control | 読んだ範囲（patchと`media/`）に加える処理は無い | 確認していない | 確認していない | 既定で送る | 不明．ページから見えるが，方式の選択に使う理由は見つからない |

ページから見えない差は，区間の取得をWebKitが行うかChromiumが行うか，rendererの選び方，MSEの中継の有無である．Araratの起動の形（空のデータのディレクトリ）も違うが，Compassの確認の時の条件は公開されていない．

見せ方が大きく違う2つのブラウザが，どちらも`data:`を受け取っている．Araratの見せ方はそのうちのCompassに近い．したがって(A)の方が可能性が高いが，公開の資料だけでは決まらない．直接確認する方法は，Compassの配布版で今のSpotifyを1回再生する事だけで，アカウントを使うのでownerが決める．(B)を強く支持する差は無いので，Compassに合わせる変更はしない．

再生できるかどうかは，(A)と(B)のどちらかには依存しない．`data:`と`blob:`のどちらのHLSも読めれば，ページがどちらを選んでも同じ経路で再生できる．そこで，HLSのBlobも読む形にした（4.1節の1）．

## 6. 映像を加える時の追加

今は作成しない．加える時に増える物を一覧にする．

| 種類 | 増える物 | 159での適用 |
| --- | --- | --- |
| MSEの中継 | `media/filters/chunk_demuxer.{h,cc}`のpatch（追加129行），`webkit_mse_relay.*`の観察者と保存，再生ページのMSEの操作，バイト列の受け渡し | 適用できた |
| CDMとrenderer | `media/base/cdm_context.{h,cc}`（43行），`web_media_player_impl.cc`（17行），`pipeline_impl.cc`と`demuxer.{h,cc}`（14行），`sinf`の鍵の要求，標準のEMEのsession，要素へのMediaKeysの関連付け（3.6節の決まり7を外す） | 適用できた |
| 映像の合成 | `components/viz/service/display/`の5個と`display_embedder/output_presenter_gl.cc`（計200行），`ui/accelerated_widget_mac/`の3個（57行），`ui/gl/ca_renderer_layer_params.h`（4行），`chrome/gpu/`の2個（18行），`ui/external_layer/`（約300行） | 適用できた．先行のレビューでは，このうち6個が158.0.8127.107に適用できなかった |
| サイトの対応 | MediaCapabilitiesのpatch（8行），frameの数の報告，`media_options.gni`のAC-3（6行），Safariの層の残り，サイトごとの確認 | 適用できた |
| 非公開のAPI | `CAContext`と`CALayerHost`（Chromiumが既に使っている），`_setWindowOcclusionDetectionEnabled:`．映像は，画面に出ている窓と描画が必要なので，音だけの構成では足りない見込みである | 未確認 |

patchは22ファイル，追加は約500行増える．映像の合成のpatchは159向けに書かれており，vizの3個，`ui/accelerated_widget_mac`の2個，`ui/gl`の1個が158に適用できなかった（2026-12-27の先行のレビューの結果で，この文書では再実行していない）．メジャーバージョンが1つ違うだけで該当箇所に上流の変更が入るので，Chromiumの更新のたびに手作業で修正する前提になる．

Spotifyの`blob:`がMSEだった場合は，音だけのMSEの中継が必要になる．映像の合成は要らない．試作はしていない．Compassのcommit 647cb87eの行数から見積もった値は次のとおりである．

| 加える物 | Compassの行数 | Araratの見積もり |
| --- | --- | --- |
| `chunk_demuxer.{h,cc}`のpatch（全部のMSEの操作を観察者に渡す） | 追加129行 | 新しいpatch 1個，約130行 |
| rendererの選択とCDMの識別（`cdm_context.{h,cc}`，`pipeline_impl.cc`，`demuxer.{h,cc}`，`web_media_player_impl.cc`） | 追加74行 | 新しいpatch 1個，6ファイル，約60行．既にある条件付きのfactoryで足りれば減る |
| `webkit_mse_relay.{h,cc}`（操作の保存と中継） | 591行 | 約450行 |
| 再生ページのMSEの操作 | `webkit_player.html`の約130行 | 約120行 |
| browserの側の受け渡し（mojom，プレイヤー，バイト列のscheme handler，操作ごとの検査と上限） | 約200行．検査と上限は無い | 約350行 |
| 鍵の要求（`cenc`，`sinf`と，標準のEMEのsession） | `webkit_cdm.*`と`safari_page.js`の一部 | 約150行 |
| 試験 | `webkit_mse_relay_unittest.cc`の118行ほか | 約400行 |

製品の行は約1,250行，patchは2個で8ファイル増える．プレイリストの検査と再構成，区間の取得は，MSEでは使わない．

MSEでは，成り立つかを確認できていない事が3つある．Spotifyが使う音の形式とコーデックが，WebKitのMSEで再生できるか（FLACとOpusのMP4には，WebKitは偽を答える）．Spotifyの鍵の要求の形（`skd`でない場合）に，再生ページの旧式か標準のsessionで応えられるか．ページのSourceBufferの状態とWebKitの状態のずれ（退避，時刻，エラー）を，音だけで長時間保てるか．どれも，方式がMSEだと分かった後に，段階3と同じ形の記録を先に取らないと決まらない．

音だけの設計のうち，映像でもそのまま使う物は，対象の判定，User-Agentの観察者，data storeとその消去，通知，上限である．書き直す物は，再生ページとその窓，プレイヤー，renderer，CDMである．MSEのバイト列はrendererからbrowserに届くので，4.1節の区間の取得は映像では使わない．映像を加える時に，今は使わない抽象を先に入れておく所は無い．

Araratの描画（C1，タブのviewをページのカードに置く方式．`docs/architecture.md:106-110`）で未確定の所は次のとおりである．

- C1でも，タブごとにChromiumのcompositorがあり，穴の合成はその下のCA layerで行う．窓の作りの違いだけで動かなくなる根拠は見つかっていない．ただし動かして確認していない．
- AraratのPiPは専用のwidgetである（`engine/ararat/ararat_video_overlay_window.cc:60`）．1つの`CAContext`を2つの`CALayerHost`で同時に表示できるかは，Compassでも未確認である（`docs/design/webkit-player.md:410-412`）．
- 分割の切り抜き，タブを隠した時のcompositorの再作成，画面の取り込み（`engine/ararat/ararat_capture.mm`）での映像の扱いは未確認である．
- タブの切り替えの時間（C1を選んだ条件）への影響は未計測である．

## 7. 実装の順

「Spotifyが鍵を出すか」を，段階3で確認する．それより前に必要な物は，段階0から段階2と，下の「段階3の前に満たす条件」である．永続のdata store，消し方，設定の画面，通知の文は，段階3の後に作成する．段階3は非永続のdata storeで行うので，WebKitの側に残る物は無い．Chromiumの側に残る物（Spotifyのログインとページのデータ）は，段階3のためだけに作るデータのディレクトリの中に限る．

| 段階 | 内容 | 合格条件 | アカウント | 止める条件 |
| --- | --- | --- | --- | --- |
| 0 | Chromium 159への更新が済んだエンジンで，4つのpatchの枠だけを入れる．hookは未設定のままにする | buildが通る．hookが未設定の時，既存の検査の結果が変わらない | 不要 | vizに触る必要が出る．patchのファイルが15個を超えた時は，止めずに，増えた理由と範囲を報告する |
| 1 | Chromiumの側の全部．User-Agent，Safariの層，鍵の方式，URL用のdemuxer，renderer，Mojoの窓口，CDM，世代，上限，記録の制限．再生ページは，検査の時だけ使う偽の物（WKWebViewを使わず，通知と応答を検査が指示する）にする | 下の「段階1の合格条件」 | 不要 | 一覧の外の文書に変化が出て，1日で直らない |
| 2 | 本物の再生ページ（非永続のdata store），プレイリストの再構成，区間の取得，content rule list．手元のサーバーの，暗号化していないHLSと，`skd`の鍵のタグを持つHLSを再生する | 下の「段階2の合格条件」 | 不要 | 画面に出さない窓でも，画面の外の窓でも，`_setWindowOcclusionDetectionEnabled:`を使っても音が続かない．WebKitからのhttpかhttpsの接続を0件にできない．手元のアドレスかプロキシ経由の接続に，HTTPの要求が届くのを止められない |
| 3 | agentが，Developer IDで署名したbuildを，普段とは別のデータのディレクトリで開き，ownerが，この確認のために用意したアカウントでログインと再生だけを行う．プロキシは使わない．確認の後に，そのディレクトリを消す．前半は記録だけで，2.2節の形（タグの名前，範囲の書き方，区間の数，URLのホスト名）を，記録の引数を付けたbuildが自分で書き，WebKitには渡さない．後半は，構文と許可するホストを確定したbuildで，1曲を再生し，`createSession`のデータが鍵の要求の初期化データで始まるか（真偽値）も記録する．手順は下の「段階3の手順」 | 同じ曲を，シークせず，曲送りせずに30秒再生する．鍵が使える状態の通知が届き，10秒を過ぎても実際の音が続く | 必要 | ライセンスサーバーが鍵の要求を拒否する．ログインで追加の確認か制限が出る．どちらの場合も，同じアカウントで再試行しない |
| 4 | 永続のdata store，所有の記録，プロファイルの削除，閲覧データの消去（3.7節） | 指定したデータが消え，対象でないプロファイルと，期間より前にしか使っていないdata storeが残る．2時間前から再生中のdata storeが，「直近の1時間」の消去で消える．複製したユーザーデータのディレクトリで起動しても，元のdata storeが残る．削除の途中の終了の後，次の起動で削除が完了する．WebKitの失敗と，所有の記録を失った状態が，Araratの画面の失敗の表示まで届く | Spotifyの端末の識別の確認にだけ必要 | 削除の後にdata storeのディレクトリが残り，再試行でも消えない |
| 5 | 設定の切り替え，再生用のデータを全部消す操作（3.7節），通知の文，Site controls | 理由ごとの文が表示される．設定を切ると，サイトの動作が今と同じに戻る．全部消す操作の後，所有の記録を失った状態が解ける | 不要 | なし |
| 6 | ownerが，同じアカウントで行う．1時間の連続の再生，曲送り，シーク，再起動の後の再生，4.2節の状態，クラッシュ | 下の「段階6の合格条件」 | 必要 | 制限が出る．1時間のうちに止まり，原因がSpotifyの側にある |
| 7 | 5.2節の「不明」の項目の削除 | 通常のプロファイルで確認済みの動作が変わらない | 必要 | なし |
| 8 | 全部の検査とVMの検査を流し，Previewで既定値をownerの決定に合わせる | 既存の出荷の条件を満たす | 不要 | なし |

段階3の後半が失敗した時の進み方は，失敗の場所で決める．

| 失敗の場所 | 進み方 |
| --- | --- |
| SpotifyのページがHLSを設定しない | 「前半の判定」の(a)から(d)で場所を決め，5.1節の範囲，5.2節の項目，5.3節の差を見直す．見直しても変わらなければ止める |
| `webkitneedkey`が届かない，またはWebKitが鍵の要求を作成しない | 非永続のdata storeが原因の可能性がある．段階4を先に実装し，永続のdata storeで再実行する |
| ライセンスサーバーが拒否する | 止める |
| 区間の取得が失敗する | 結果の番号で分ける．CORSの失敗なら，CDNが許可を出していない（2.2節）．プロキシなら，プロキシを使わない接続でやり直す |
| 鍵は届くが，10秒を過ぎて音が続かず，区間の取得，鍵，世代の交替のどの失敗でもない | 区間の渡し方が原因の可能性がある．4.1節の代わりの手段に替えて再実行する |

### 段階3の前に満たす条件

| 条件 | 内容 | 段階 |
| --- | --- | --- |
| 既定で無効 | 設定の画面はまだ無い．有効にする方法は，起動の引数（`--enable-features=AraratProtectedMedia`）だけにする．`base::Feature`にすると，rendererにも同じ値が届き，patchが増えない．再生ページを作成する関数が登録されていない時は，引数を付けると観察者とhookは登録されるが，User-Agent，ページから見える値，再生は変わらない．段階2で，製品に本物の再生ページを登録した．許可するメディアのホストは`audio-ak.spotifycdn.com`だけなので，引数を付けても，ほかのホストの曲は再生しない．Araratが常に有効にする機能（Global Privacy Controlなど）の指定と，引数の指定は，1つの`--enable-features`にまとめる．別々に渡すと，Chromiumは後の1つだけを使うためである | 1 |
| 対象の判定 | `open.spotify.com`のトップレベルの文書だけ．browserが判定する（5.1節） | 1 |
| 接続先 | WebKitは通信しない．browserが取得するのは，許可するホストのhttpsのURLだけで，要求は4.1節の6の値に固定する．手元のアドレスとプロキシ経由の接続には，HTTPの要求を送らない | 2 |
| 区間の受け渡し | 範囲はbrowserが決め，応答の範囲と長さを検査する．取り消されたtaskには何も返さない（4.1節の4と5） | 2 |
| 鍵の要求の対応 | 現在の世代の鍵の要求に，番号と初期化データの両方で当てはまらないsessionを作成しない（3.6節の決まり8） | 1 |
| User-Agent | 一覧の外のホストへの，トップレベルとiframeのnavigationで，SafariのUser-Agentを送らない．一覧の中から外への，POSTのままの転送は止める（5.1節） | 1 |
| ディスクに残さない | WebKitは非永続のdata storeだけを使い，アプリを終了すると消える．区間は，ChromiumのHTTPキャッシュに入れない．段階3は，この確認のためだけに作るデータのディレクトリで行い，後で消す | 2，3 |
| 記録 | 内容を記録に出さない（4.4節）．段階3の記録は，決めた項目だけをbuildが書く（7節の「記録に入る物」） | 1，3の前 |
| 最初の失敗で止める | 記録を付けた起動では，最初の失敗で，全部のSpotifyのページの世代，session，待っている要求，再生ページを終え，ページのprocessを終了させる．その後の読み込み，sessionの作成，鍵の応答は拒否する（「最初の失敗で止まる仕組み」） | 3の前 |
| 上限 | 4.5節の表 | 1 |
| 別のレビュー | 段階1のCDMは鍵の経路を扱うので，別のレビューを受ける（`AGENTS.md`） | 1 |

段階4は，データの消し方を変えるので，別のレビューを受ける．段階3と段階6は，ownerの操作が必要である．

### 段階1の合格条件

偽の再生ページと，手元のサーバーの検査用のホストで，次を確認する．判定は，各項目の動作で行う．`WebKitMediaKeys`などの名前が存在するだけでは，合格にしない．

- 対象の文書で，`navigator.userAgent`がSafariの値になる．Safariの層の内部の構成で`requestMediaKeySystemAccess`が成功し，`createMediaKeys`でbrowserにCDMができる．
- 偽の再生ページが出した`skd`の鍵の要求が，文書の中の要素と，文書の外の要素の両方で，`webkitneedkey`として1回ずつ届く．ページが自分で発火した`encrypted`は，`webkitneedkey`にならない．ページに見える初期化データに，番号は付かない．
- `createSession`から`webkitkeymessage`，`update`から`webkitkeyadded`まで，要求と応答が往復する．再生ページに届いた初期化データ（証明書の部分を含む），鍵の応答，sessionのidが，ページが渡したバイト列とsessionに一致する．2つのsessionの応答が入れ替わらない．
- 3.6節の出来事の表の各行が，表のとおりになる．同じ要素での，鍵を外す，同じ読み込みの中での鍵Aから鍵Bへの直接の交換，`src`を替えた後の新しいsessionの3つを含む．内部のMediaKeysの作成を検査が遅らせ，その間に`src`を替えた時，前の曲のsessionの作成が偽の再生ページに届かず，前のsessionに`webkitkeyerror`が出て，新しい曲のsessionは作成できる．前後の初期化データが違う時と，同じ時の両方で確認する．再生ページの準備の間に曲を送ると，最後の`load`だけが届く．CDMとプレイヤーの切断では，未完了の要求が1回ずつ終わり，待っている要求の枠が空く．
- 4.5節の上限を超えた要求が，表の結果で返る．合計16 MiBは，段階1の操作では届かない（64件×64 KiB＝4 MiB）ので，枠を取る関数に大きい要求を渡し，予約，拒否，解放を確認する．
- 一覧の外の文書，別サイトのiframe，プライベートウィンドウ，一覧の文書で`com.apple.fps`を使った後に移動した同じRenderFrameで，User-Agent，`window`の内容，鍵の方式（Widevineを含む）が，設定が無効の時と同じである．Widevineは，合成した対応情報への能力の問い合わせで確認し，実際のCDMでの再生は確認しない．
- 設定が無効の時と，一覧の外で，`generateRequest('skd', …)`が，Chromiumの知らない種類と同じ文，同じPromiseの順で拒否され，利用の記録（UKMの`Media.EME.Usage`）を残さない．
- 通常のプロファイルを2つ使うと，再生ページと再生の状態が別になり，片方の再生ページが終了しても，もう片方の再生は続く．
- 5.1節の転送の場合（両方向．GET，POSTの302，POSTの307）で，一覧の外のホストに，SafariのUser-Agentのnavigationの要求が1件も届かない．判定は，サーバーが受け取った`User-Agent`と`Sec-Fetch-Mode`で行う．一覧の中から外へのPOSTの307では，転送先に要求が届かない．外から中へのPOSTの307では，通常のUser-AgentのPOSTが1回だけ届き，その文書は対象にならない．
- 対象の文書の`fetch`，画像，dedicated workerの要求は，一覧の外のホストにもSafariのUser-Agentで届く．その文書の中のiframeのnavigationと，別サイトのiframeの中からの`fetch`は，通常のUser-Agentで届く．
- back/forward cacheから戻った対象の文書は，同じ文書のまま対象であり，サーバーに要求が増えない．対象の文書の`blob:`の文書は，読み込み直されない．読み込み直しを予約した後に利用者が別のページへ移動した時は，その移動が成立する．

### 段階1の後に残した事

レビューで見つかり，段階2の前に直す必要が無いと判断した物である．残していた2件は段階2で済んだ．事前の描画（prerender）では，次の2つを直した．Chromiumは，事前の描画の間，rendererからbrowserへのinterfaceの要求を保留するので，文書の判定の同期の問い合わせが返らず，ページの読み込みが止まっていた．事前の描画の間は問い合わせず，対象でない文書として扱う．有効になった後は，通常のUser-Agentで読み込まれた文書なので，1回読み込み直す．起動の引数を付けた時の`Sec-GPC`は，`AraratMain`を呼ぶ最小の起動側をheadlessで動かし，ページの読み込みと`fetch`の両方に付く事を確認した．

| 対象 | 残した事 | 直す時 |
| --- | --- | --- |
| 無効の時の費用 | rendererの起動，文書の開始，鍵の方式の登録のたびに，機能が有効かを1回見る．`DemuxerManager`の作成のたびに，空のfactoryを1つ受け取る．どちらもメモリを読むだけである．起動の時間に差は見えなかった（下の「段階3の前の結果」）．再生の開始の時間の差は測っていない | 公開の前に，再生の開始の時間を比べる |
| ライセンスの同梱 | Swiftの検査は，自分で用意したBundleを読む．配布するアプリに`third_party/compass/LICENSE`が実際に入った事は検査していない | 公開の前 |
| DevTools | DevToolsで端末やUser-Agentを替えると，DevToolsの値がSafariの値より優先される | 直さない．開いた人が選んだ動作である |
| 番号が見える場合 | 文書の外の要素で，ページが`webkitneedkey`より先に`encrypted`のlistenerを付けると，そのlistenerには，先頭に番号の4バイトが付いた初期化データが見える．Spotifyは`WebKitMediaKeys`だけを使うので，影響は無い見込みである | 段階3で，必要と分かった時 |
| 同じ初期化データの要求が2つ残る場合 | 同じ曲を読み込み直し，ページが`webkitneedkey`の後，`createSession`を呼ぶ前に待つと，先に動いた前の曲の呼び出しが新しい番号を取り，新しい曲の呼び出しに前の番号が付いて拒否される．番号が決まるのは`createSession`の時で，2つの呼び出しのデータは同じなので，どちらの`webkitneedkey`に答えた物かは分からない．先に届いた番号から順に使う形は，ページが前の呼び出しを捨てた時に，新しい曲の要求を拒否するので採らない．WebKitも同じ動作である．前後の2つを同じ順で呼ぶと，先の呼び出しが鍵の要求を取り（偽の証明書のエラー6まで進む），後の呼び出しはエラー1になった（2026-12-28．macOS 27.2，WKWebViewの単体の確認）．前後の曲は同じ鍵なので，先の呼び出しのsessionで再生できる | 直さない．Safariと違う動作が段階3で見つかった時に見直す |

### 段階3の前に確認できず，残した事

終了の検査は，タブ，窓，プロファイル，browserの終了のそれぞれについて，鍵を待つ間と区間を待つ間にbrowser testで行う．再生ページとWebKitのprocessが残らない事を確認する．browserの終了では，検査のprocessも続けて終わるので，再生ページが無くなる事だけを見る．browser testで確認できない物は，次のとおりである．

| 対象 | 残した事 | 確認する時 |
| --- | --- | --- |
| Araratの窓での終了 | macOS 27のVMでは，⌘Qとプロファイルの削除を確認した（下の「段階3の前の結果」）．macOS 26.4では確認していない | 段階5の前に，VMの検査で行う |
| ライセンスの応答を待つ間の終了 | 手元では，本物の証明書とライセンスサーバーが無いので，鍵の要求がページに届いた後，応答を待つ状態を作成できない | 段階6 |
| 鳴っている間のタブの破棄 | 鳴っている`WebContents`を，rendererの終了を待たずに破棄すると，browserが異常終了する．`WebContentsImpl`の中では，音の監視役（`AudioStreamMonitor`）が文書より先に破棄され，文書の後始末がそれに触るためである．unit testで起きた．製品のタブと窓を閉じる操作で起きるかは，確認していない．直す案は，`ProtectedMediaDocument`が`WebContentsDestroyed`で再生を終える事である | 公開の前 |
| システム設定のプロキシ | Macの設定を変える必要があるので，検査していない．固定，PAC，プロファイル，拡張機能の設定と同じ判定を通る | 公開の前に，VMで行う |
| macOSの診断の記録 | 異常終了の記録（`~/Library/Logs/DiagnosticReports`）に，URLや鍵の要求の中身が入らないかは確認していない．段階3では，ownerの普段のホームフォルダにでき，自動では消えない | 段階6 |

### 段階2の合格条件

| 検査 | 合格条件 |
| --- | --- |
| 再生 | 手元のHLSで，再生，一時停止，シーク，曲の終わり，曲送りが成立する．10分の連続の再生で，意図しない停止が0回である |
| 接続先 | 手元のサーバーに，WebKitからの接続が0件である（下の結果の「再生中のWebKitの接続」と「WebKitが試みる接続」の範囲で測る）．区間の要求は，全部Chromiumから届き，`Origin`が付き，サーバーが先に設定したCookieが付かない．プレイリストに，許可していないホスト，列挙に無いタグ，302を返す区間，CORSの許可を返さない区間を入れた時，再生が拒否され，理由が表示される．302の転送先には，要求が届かない．理由の表示は段階5で作成するので，段階2では，要素が`error`になる事で判定する |
| 手元のアドレスとプロキシ | 手元のアドレスへの許可（下の「検査の時の接続先」）を外した時と，プロファイルに手元のプロキシを設定した時，区間のサーバーにHTTPの要求が1件も届かず，要素が`error`になる |
| 区間の範囲 | 開始位置を省略した範囲と，範囲の無い初期化の区間を持つプレイリストが再生でき，サーバーに届く`Range`が，元のプレイリストの範囲と一致する．範囲を決められないプレイリスト，範囲を無視して200を返す区間，長さの違う206，4 MiBを超える区間は，拒否されるか失敗になる |
| 取り消しと遅い応答 | 応答を3秒遅らせても，再生が続く．応答の前のシークと曲送りを20回繰り返した後，browser processが終了しておらず，待っている要求の枠が0に戻り，最後の曲が再生される |
| ディスク | サーバーがキャッシュできる応答を返していても，同じ曲を2回再生すると，サーバーに区間の要求が2回届く．終了の後，プロファイルのHTTPキャッシュに区間が無い |
| 時刻 | 再生中の，再生ページの時刻とChromiumの要素の時刻の差が1秒以内である．再生ページの報告を止めた時，要素の時刻は2秒を超えて進まない |
| シーク | 完了の後の時刻の差が0.5秒以内である．数分の音で，離れた位置へのシークの時に届く区間の要求の数と，完了までの時間を記録する（2.1節の確認では，間の区間が全部要求された） |
| 消音 | 再生の開始の前，曲送り，復帰の後のどれでも，タブの消音中に音が出ない |
| 曲送り | 連続して操作した後，最後に指定した曲だけが再生され，前の曲の通知が反映されない |
| 鍵の要求 | `skd`の鍵のタグを持つHLSで，鍵の要求がページの`webkitneedkey`まで届く．偽の証明書でのエラーが，ページの`webkitkeyerror`まで届く．鍵が使える状態にならないまま15秒たつと，要素が`error`になり，`play()`が失敗で終わる．その後，再生ページに待機が残らず，processの優先度が下がる（WebKitの`<video>`は，鍵のエラーの後も`error`にならずに待ち続ける．2.1節） |
| WebKitの終了 | 初期化中，再生中，一時停止中で終了させる．未完了の要求が失敗で終了し，新しい読み込みで再生できる |
| 記録 | 検査用の識別の文字列（URL，初期化データ，鍵の応答に入れる）が，Araratの通常の記録と詳細の記録，エラーの表示に出ない |
| ほかの確認 | MediaSessionが操作できる状態で再生中になる．WebKitが自分で止まった時と再開した時に，ページの要素が同じ状態になる．途中の区間が届かない時に，要素が`error`になる．区間のホストを遮断する拡張機能を入れた時の動きを記録する．メディアキー，Now Playing，1分のスリープと復帰での動きは，ownerのMacの操作が要るので，段階3の後半と段階6で記録する |

時刻，シーク，外挿の数値は，下の結果を受けて，提案の値のまま確定した．

### 段階2の結果（2026-12-28）

macOS 27.2.1，Chromium 159.0.8154.113で，本物の再生ページと手元のサーバーを使って計測した．素材は暗号化していない無音のAACと，それに`skd`の鍵のタグを付けた物である．

| 対象 | 結果 |
| --- | --- |
| 10分の連続の再生 | 604.48秒の間に，再生ページの時刻が604.48秒進んだ．意図しない停止は0回，報告の間隔は最大0.26秒，要素との時刻の差は0秒だった．3回の計測では，報告の間隔は最大0.30秒，時刻の差は最大0.03秒だった |
| タブを隠した時 | 再生の途中でタブを非表示にしても，10秒を超えて続き，時刻の差は1秒以内だった．別のSpaceや隠れた窓では，Chromiumは同じ非表示の扱いにする．再生ページの窓は，どの状態でも画面に出ない |
| 離れた位置へのシーク | 240秒の音で，1秒の所から230秒へのシークは0.25秒で終わり，届いた区間の要求は8件だった．間の区間は全部は要求されなかった |
| WebKitの接続 | WebKitに，手元のサーバーのhttpの区間を直接書いたプレイリストを渡し，`fetch`と画像の読み込みも実行した．届いた要求は0件だった．content rule listの無いWKWebViewからは，同じサーバーに届いた．これは，そのサーバーに届いた要求だけの結果である．接続は，下の「段階3の前の結果」で測り直した |
| 手元のアドレスとプロキシ | 手元のアドレスと，起動の引数で設定した固定のプロキシの，どちらもHTTPの要求は0件だった．エラーは，手元のアドレスが−385（`ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS`），プロキシ経由が−2（`ERR_FAILED`）だった |
| 拡張機能の遮断 | 要求は0件，エラーは−20（`ERR_BLOCKED_BY_CLIENT`）だった |
| 読み込み中の優先度 | 読み込みの間，再生ページのprocessの優先度は，表示中のページと同じだった．再生できる状態になり，一時停止のままだと，backgroundに下がった |
| 応答の制限時間 | WebKitは，区間の応答を10秒待ち，届かなければ取り消す．途中の区間では`<video>`を`error`にせず，要求もやり直さないので，曲が黙って止まる．browserは9秒で取得を失敗にし，再生のエラーにする．browser processのmain threadが10秒を超えて止まった時は，browserが答えられないので，エラーにならずに止まる |
| WebKitが自分で止まった時 | 再生ページの`<video>`を直接止めると，ページの要素が一時停止になり，再開すると再生中に戻った |
| 同じ区間の要求 | WebKitは，同じ区間を2回要求する事がある．Chromiumは，そのたびに取得する |
| 機能が無効の製品 | 段階2の前のエンジンと，ページから見える値，要求のheader，読み込むライブラリ（1,160個）が一致した．WebKitはリンクしておらず，有効にした場合も，最初の再生ページを作成するまで読み込まない |

### 段階3の前の結果（2026-12-28）

macOS 27.2.1，Chromium 159.0.8154.113，手元のサーバーと架空の素材で計測した．配信サイトには接続していない．

| 対象 | 結果 |
| --- | --- |
| 再生中のWebKitの接続 | 暗号化していないHLSを9秒間，再生，一時停止，シークした．WebContent，Networking，GPUの3つのprocessについて，`lsof`で72回見たTCPとUDPのsocketは0件，システムの記録（`com.apple.network`）にある接続の開始は0件，`mDNSResponder`への名前解決の依頼は0件（同じ間のほかのprocessからは101件）だった．遮断の無いWKWebViewの接続は，`lsof`とシステムの記録の両方に出たので，この方法で見える |
| WebKitが試みる接続 | 再生ページで，httpの区間，`fetch`，`sendBeacon`，画像，音，WebSocket，`<link>`（`icon`，`preconnect`，`dns-prefetch`，`prefetch`，`stylesheet`），MediaSessionの画像に，手元のサーバーのURLを指定した．サーバーが受けた接続（要求ではなく接続）は0件だった．続けて，遮断の無いWKWebViewから接続すると1件になった |
| 上の2つに含まれない物 | WebKitの代わりに動くmacOSのprocess（証明書の確認，FairPlayの鍵の処理など）の接続と，本物の鍵を使う再生は計測していない．したがって，「WebKitからの接続が0件」と言えるのは，上の条件での3つのprocessについてだけである |
| 拡張機能の転送 | `declarativeNetRequest`で区間の要求を別のホストに転送させても，元のホストにも転送先にも要求は届かず，要素が`error`になった．直す前は，転送先に要求が届いていた |
| プロキシの設定 | 固定，PAC，プロファイル，拡張機能（`chrome.proxy`）の4つの設定で，プロキシに`CONNECT`は届くが，区間のHTTPの要求は0件で，要素が`error`になった．Chromiumの検査（`LocalNetworkAccessChecks`）を外した時は，区間の取得を始めず，プロキシへの`CONNECT`も，区間の要求も0件だった |
| 失敗と切断の後の待機 | 区間が届かない時，鍵が15秒届かない時，待つ間に要素を破棄した時のどれでも，再生ページの待機は0件になり，processの優先度が下がった．3秒間音を鳴らした後，再生ページの中で直接`<video>`を空にした時は，下がるまでに11秒かかった．browserの操作を通していないので，WebKitの側の動作である |
| 鍵の要求の数 | 同じ鍵のタグが2つあっても，待つ間にシークしても，WebKitからの鍵の要求は1件だった．違う鍵が2つある時は，1つ目が使える状態になるまで，2つ目は要求されなかった |
| 引数の無い起動の時間 | この機能を加える前のエンジン（`265f6bec9`）と，段階3の前の直しを終えたエンジンを，headlessで交互に40回ずつ起動した．browserの準備ができるまでの中央値はどちらも161 msで，組ごとの差の中央値は0.5 ms（95%区間は−1.1から2.6 ms）だった．最初のページのscriptが動くまでは295 msと297 msで，差は2.3 ms（−1.3から6.1 ms）だった．計測の間のload averageは12.7から15.2で，ほかの作業も動いていた．差は見えず，あるとしても数ms以下である．Swiftの側の起動は含まない |
| 専用のホームでの再生 | `CFFIXED_USER_HOME`を空のディレクトリに向けても，再生の検査は同じ結果だった．そのディレクトリにも，本物の`~/Library`の`WebKit`，`Caches`，`HTTPStorages`にも，新しい項目はできなかった |
| 拒否された後のライセンスの要求 | 手元の偽のサイトが，鍵の要求を受けた後に，ライセンスの代わりのPOSTを，成功するまで送り続けた．サーバーは毎回403を返した．最初の拒否で全部のページが終了し，その後の2秒間に届いた要求は0件だった．サイトが50 ms待って再送する時，届いた要求は，ページからでもWorkerからでも1件だった．待たずに再送する時は，サーバーが応答に20 msかける条件で，40回のうち35回が1件，5回が2件だった．応答が1 ms以下で返る条件では，40回のうち33回が1件，残りは2件か3件で，1回だけ10件だった．拒否を検出する部分を外すと，15秒の期限までに264件と275件が届いた |
| Araratの窓での終了 | 使い捨てのVM（macOS 27）で，SwiftのAraratを偽のサイトにつないだ．エンジンは，許可するホストの一覧に偽のサイトだけを入れた確認用の物である．Little Windowでは，区間を待つ間，鍵を待つ間，再生中のそれぞれで，通常のタブでは，鍵を待つ間と再生中に，⌘Qを押した．どれも，1回目に終了の確認が出て，2回目でAraratのprocessもWebKitのprocessも0件になった．異常終了は0件だった．記録の最後の行は，再生中なら`ended left`，鍵を待つ間なら`stopped key-abandoned`である |
| 再生中のプロファイルの削除 | 同じVMで，2つ目のプロファイルのLittle Windowで再生したまま，そのスペースとプロファイルを削除した．プロファイルは，そのスペースを全部削除するまで削除できないので，通常のタブは先に閉じている．スペースの削除の後も再生は続き，プロファイルの削除でLittle Windowが閉じて，記録は`ended left`になった．プロファイルのディレクトリは無くなり，WebKitのprocessは，ページを持たないGPUのprocessだけが残った．その後，残ったプロファイルで再生でき，⌘Qで全部のprocessが終わった．削除の時に，Chromiumがアプリ用のフォルダにアイコンを付ける処理（`shortcuts::SetIconForFile`）の警告が，診断の記録に1件できた．Araratは動き続け，この処理は保護された再生のcodeを通らない |
| Araratの窓での失敗 | 同じVMで，鍵が届かないまま15秒待つと，記録に`stopped key-late`が1行だけ書かれ，ページが「This page crashed」に変わった．読み込み直すと，通常のUser-Agentのページになり，鍵の要求は増えなかった |
| 起動し直した時のタブ | 同じVMで，「When Ararat opens」を「Open a new window」にして起動し直すと，前のタブはサイドバーに残るが，ページは読み込まれず，サーバーへの要求は0件だった |
| 直しを外した時 | 記録，停止，プロキシ，listener，離脱の直しを16か所に分け，1か所ずつ外して検査を流すと，どれも対応する検査が落ちた |

WebKitの接続の記録は，browser testを1つのprocessで流し，その間に次の2つを繰り返した．

```sh
launchctl print pid/<browserのpid>   # com.apple.WebKit.WebContent，Networking，GPUのpidを得る
lsof -nP -a -i -p <上のpid>
```

終わった後に，`log show --info`で，同じpidの`nw_connection_create`の行と，`mDNSResponder`の`client pid`の行を数えた．

### 段階3の手順

agentが，普段のAraratとデータの場所を分けた，確認用のAraratを開く．ownerは，この確認のために用意したSpotifyのアカウントでのログインと，再生だけを行う．その後にagentが記録を読み，下の表で判定する．agentは，Spotifyのページを操作しない．

守る事は3つである．

- 再生ボタンを押すのは1回である．音が出なくても押し直さない．
- 追加の確認，画像の確認，制限の通知が出たら，そこで止める．同じアカウントで試し直さない．
- DevToolsを開かず，拡張機能を入れない．拡張機能が遮断した通信も，ライセンスの拒否と数えて止まるためである．DevToolsを開くと，記録に`devtools`の行が出る．

記録を付けた起動は，前の窓とタブを復元せず，空の窓を1つ開く．前のタブはサイドバーに残るが，押すまで読み込まれない．

段階3では次の命令で確認用のAraratを開いた．`T`は，この確認だけに使う空のディレクトリである．段階5以降は起動引数だけでは有効にならない．再生の設定と再起動の手順は3.9節に従う．

```sh
T="$PWD/.scratch/protected-media"; mkdir -p "$T/home"
CFFIXED_USER_HOME="$T/home" "<確認用のArarat.app>/Contents/MacOS/Ararat" \
  --user-data-dir="$T/profile" --ararat-db="$T/workspace.sqlite" --use-mock-keychain \
  --enable-features=AraratProtectedMedia,AraratProtectedMediaRecord
```

記録は`$T/profile/protected-media-record.txt`にできる．`--use-mock-keychain`では，Cookieの暗号化の鍵が固定の値になるので，`T`にあるログインの情報は守られていない．終わったら`T`を消す．

#### 前半の結果（2026-12-28）

許可するホストの一覧が空のbuildで，3回記録した．どのプレイリストもbrowserが拒否し，WebKitには何も渡らず，鍵の要求も起きていない．3回目の記録（エンジンは`ea026ede3e87`）の判定は(e)である．再生ボタンの後の行は，2回の操作で同じだった．

| 項目 | 記録 |
| --- | --- |
| 渡し方 | `blob:`のHLSを`<source>`で渡す．行の順は，`webkit-keys made`，`source blob`，`create-keys made`である |
| 大きさ | `data:`のURLにして11,866文字，116行．区間は36個で，最大163,033バイト |
| 区間 | `EXTINF`と`EXT-X-BYTERANGE`（長さと開始位置）が36個ずつ．URLは全部https |
| 初期化の区間 | `EXT-X-MAP`が1個．`URI`はhttps，`BYTERANGE`は長さと開始位置 |
| 鍵 | `EXT-X-KEY`が1個．属性は，`METHOD`（`SAMPLE-AES`），`URI`（`skd`），`KEYFORMATVERSIONS`（1），`KEYFORMAT`（`com.apple.streamingkeydelivery`）の順 |
| ほかのタグ | `EXTM3U`，`EXT-X-VERSION`，`EXT-X-TARGETDURATION`，`EXT-X-MEDIA-SEQUENCE`，`EXT-X-PLAYLIST-TYPE`（VOD），`EXT-X-ENDLIST`が1個ずつ |
| ホスト | 37個のURLが全部`audio-ak.spotifycdn.com` |

記録に無い事は2つある．`EXT-X-KEY`が何番目の区間の前にあるかと，`EXTINF`などの値の書き方である．前者は，0，1，3個目の区間の後に置いた作り物の，どれも受け付ける事を検査した．後者は，HLSの仕様（RFC 8216）どおりの書き方だけを受け付ける．

3回目の途中には，ページの読み込みが3回あった．ownerの答えでは，637795の`reload=1`は自分の読み込み直し，662261の`by-page=1`はログインの後の移動である（行との対応は推測である）．ログインが残っていなかった可能性があるので，後半は，ログインを確認する段を再生の前に置く．理由は「ログインが残らない理由」に書いた．

#### 後半（1曲を1回）

| 順 | する人 | する事 | 確認する事 |
| --- | --- | --- | --- |
| 1 | agent | `scutil --proxy`を実行し，後半のbuildを前半と同じ`T`で開く | プロキシが無い．最後の`started engine=`が，buildした版と同じである |
| 2 | owner | `https://open.spotify.com/`を開く．ログインしていなければ，ここでログインする | 自分のアカウントの画面が出る |
| 3 | owner | 10秒，何も押さない | — |
| 4 | owner | 3分より長い曲の再生ボタンを1回押し，40秒そのまま聞く | 10秒を過ぎた後も音が続く |
| 5 | owner | 音が聞こえた秒数と，押し間違えた物があればそれを，agentに伝える | — |
| 6 | agent | 記録を読み，「後半の判定」で決める | — |

押し間違えても，やり直さない．鳴っている曲を，そのまま40秒聞く．

| 押し間違い | 記録に起きる事 |
| --- | --- |
| 一時停止，シーク | 同じ再生が続く．`played=`は，鳴った時間だけを数える |
| 曲送り，別の曲，読み込み直し | 前の再生の行は残り，次の`playlist accepted`から別の再生になる．どちらか1つが30秒続けば判定できる．鍵を求めるのは，1回の起動で3曲までである |
| 鍵を待つ間（再生ボタンを押した直後）の，曲送り，別の曲，読み込み直し | `stopped key-abandoned`で全部止まる．起動し直さずに，agentに伝える |

#### 後半の前に手元で確認した事（2026-12-29）

Spotifyには接続していない．偽のページが，前半の記録と同じ順（`webkit-keys made`，`<source>`のBlob，`create-keys made`）で呼び，製品の値のままの一覧で動かした（`ProtectedMediaOnePlayTest`，`ProtectedMediaWebKitTest.AsksForKeysAsWebKitDoes`）．

| 対象 | 結果 |
| --- | --- |
| プレイリスト | 前半の記録と同じ属性の順と行数の作り物を受け付けた．構文は何も足していない |
| 押す所から終了まで | 「後半の判定」で使う行が全部，この順で出た．`stopped`は無く，URLと鍵の中身も記録に出ない |
| 押し間違い | 一時停止，シーク，次の曲，読み込み直し，その後のライセンスの拒否（403）を続けても，最初の再生の`usable=1`と`played=30`以上の行が残った |
| 本物のWebKitとの比較 | 同じscriptを，Araratのページと，WKWebViewの中の両方で動かした．`webkitneedkey`の対象，`initData`の型と長さと並び，`webkitKeys`，`keySystem`，偽の証明書でのエラーの形が一致した．`sessionId`だけが違った |
| `sessionId` | WebKitは，sessionの作成の直後も後も空の文字列を返す（macOS 27.2）．Araratは，作成の直後は空で，後から自分の番号に変えていた．`sessionId`でsessionを引くページでは，鍵の応答を渡す先が見つからず，再生が止まる．後から変えるのをやめた．WebKitの開発中のコードは，最初から決まった値を返す形に変わっている．Safariがその形になったら，比較の検査が落ちる |

FairPlayの部分は，検査のコードが代わりをする．プレイリストから`EXT-X-KEY`の行を外してWebKitに渡し，鍵の要求とメッセージと，鍵が使える状態の通知を，検査のコードが返す．本物の証明書での鍵の要求，Spotifyが鍵を出すか，鍵が届いた後にWebKitが区間を復号できるか，CDNがCORSの許可を出すかは，後半でだけ分かる．

#### 後半の結果（2026-12-29）

**合格．1番目の再生である．** 使ったのは84b6b25199d5のbuildで，ownerが再生ボタンを1回押した．

| 確認した事 | 結果 |
| --- | --- |
| 鍵 | `key-request`（96バイト）から0.5秒後に，`usable=1 code=0 system=0`が届いた．Spotifyは鍵を出し，WebKitは応答を受け付けた |
| `createSession`のデータ | 鍵の要求の初期化データで始まる（`starts-with-request=1`） |
| 再生 | `second=40 played=30`を過ぎ，一時停止まで約124秒続いた |
| 音 | ownerは「10秒を過ぎても音は途切れず聞こえた」と答えた |
| 曲のデータの取得 | 記録された区間は全部`whole=1 net=0 http=206`で，`refused`と`stopped`は無い |

読み込みから再生まで約3秒で，10秒は待っていない．後半の判定には影響しない．シーク，曲送り，再起動の後の再生，1時間の連続の再生，広告の時の動作，「再生中」の項目の数は確認していない（段階6）．

#### 後始末

| 順 | する人 | する事 |
| --- | --- | --- |
| 7 | owner | `https://www.spotify.com/account/`で，全部の端末からログアウトする |
| 8 | agent | 自分が開いたAraratを終了し，`T`を消す |

数日のうちに後半を行わない時も，7と8を行う．

#### 前半の判定

前半は(e)で終わった．後半で`playlist accepted=1`が出ない時に，ページがどこで止まったかを，この表で決める．最後の`document`の行より後だけを見る．上から順に見て，最初に当てはまった行で決める．

| 順 | 記録 | 判定 |
| --- | --- | --- |
| 1 | `document`があるのに，`layer`の行が無い | 決められない．ページの動きを記録しない古いbuildである |
| 2 | `document`の行が1つも無い．または`layer missing`がある | (a) 機能が働いていない |
| 3 | `source hls-data`か`source blob`があり，その後に`playlist-host`の行がある | (e) 形を記録できた |
| 4 | `source hls-data`か`blob-is-playlist yes`があるのに，`playlist-host`の行が無い．`page-full`がある．または`stopped session`のほかの`stopped`がある | 決められない．プレイリストを読めていないか，記録が途中で終わっている |
| 5 | 手順3の10秒の後に，`click`，`key`，`play called`のどれも無い | (d) 再生の操作が届いていない |
| 6 | `com.apple.fps`についての`key-system`が，全部エラーの名前で，`granted`が1つも無い．`com.apple.fps`についての`webkit-keys`か`create-keys`，または`certificate`，`generate-request`の行に，エラーの名前か`no`がある．または`stopped session`がある | (c) 鍵の問い合わせで断られた．どの問い合わせかは，その行の語で分かる |
| 7 | `source`の行（`hls-data`のほか），`source-buffer`，`play called`，`frame-source`のどれかがある | (b) hls以外の方式を選んだ．方式は`source`と`source-buffer`の語で，iframeの中の再生は`frame-source`で分かる |
| 8 | 上のどれでもない | (d) 再生の操作は文書に届いたが，ページが再生を始めていない |

`com.widevine.alpha`と`com.microsoft.playready`のエラーは，本物のWebKitと同じなので，6に数えない．(b)では，`click`より前の行が読み込みの時の準備，後の行が再生の操作の結果である．`source blob`の中身は，次の行で決まる．

| 記録 | 中身 | 次にする事 |
| --- | --- | --- |
| `plays blob …`と`blob-is-playlist no` | プレイリストでないファイル | 型の語と，`element`，`element-error`の行から，音のファイルかを見る |
| `plays media-source`か`plays managed-media-source` | MSE | `sourceopen`と`source-buffer`の行で，どこまで進んだかを見る．再生には，6節のMSEの中継が必要である |
| `plays media-source-handle` | workerの中のMSE | 同上．workerの中の操作は記録に出ない |
| `plays other` | ページのほかの場所（iframeなど）が作成したURL | 記録を増やさないと決まらない |

1回目の記録（2026-12-28）は，`document`はあるが`layer`が無いので，1の「決められない」になる．2回目の記録（同日）は(b)で，`blob:`の中身を記録する行がまだ無かった（5.4節）．3回目の記録（同日）は(e)である．

`document`の行が増えた時は，その前の`load`の行を見る．`by-page=1`はページが自分で読み込んだ事，`by-page=0`はページの外（読み込み直しのボタン，⌘R，アドレスの入力）で始まった事を表す．

#### 後半の判定

記録を，`playlist accepted=1`の行ごとに区切り，1つを1回の再生として読む．1つの再生は，次の`playlist accepted`の行の前までである．曲が替わった時の`ended replaced`は，次の`playlist accepted=1`のすぐ後に出るが，前のプレイヤーの終了を表す．要素が曲の末尾に到達した事を示す`ended`イベントとは別である．上から順に見て，最初に当てはまった行で決める．

| 順 | 記録と，ownerが聞いた事 | 判定 | 残す語 |
| --- | --- | --- | --- |
| 1 | どれか1つの再生に，`usable=1`のある`key`の行と，それより後の，`second=`と`played=`がどちらも30以上の`state playing=1`の行がある．ownerは，10秒を過ぎた後の音を聞いた | 合格 | 「合格」．何番目の再生か |
| 2 | 記録は1と同じだが，10秒を過ぎた後の音が，聞こえなかったか，途切れた | 不合格 | 「不合格，音」と，聞こえた秒数 |
| 3 | 記録のファイルが無い．`stopped record-full`か`stopped record-unwritten`がある．または，`stopped`の行が無いのに，ページが「This page crashed」に変わったか，Araratが終了した | 観測できなかった | `stopped`の後の語か，「記録なし」か，「記録の無い終了」 |
| 4 | `stopped key-abandoned`がある | 観測できなかった | 「鍵を待つ間の操作」 |
| 5 | ほかの`stopped`がある | 不合格 | `stopped`の後の語と，その1つ前の行の語と数値 |
| 6 | `playlist accepted=1`か，`usable=1`のある`key`の行が無い．または，`second=`と`played=`の両方が30になる前に，一時停止，シーク，曲の交替，読み込み直し，終了があった | 観測できなかった | 無い行の名前か，「操作」と，最後の`played=`の数 |
| 7 | 上のどれでもない | 不合格 | 「不合格，30秒続かない」と，最後の`played=`の数 |

1に当てはまる再生があれば，その後の操作や`stopped`の行で，判定は変わらない．

止まった場所は，最後の行で分かる．

| 記録 | 起きた事 |
| --- | --- |
| `playlist-host`に`audio-ak.spotifycdn.com`のほかの名前か番号があり，`stopped playlist` | その曲は，許可していないホストにある |
| `playlist-host`は`audio-ak.spotifycdn.com`だけで，`stopped playlist` | プレイリストに，受け付けない形がある |
| `segment whole=0 net= http=`と，`stopped segment` | 区間を取得できない．`net=-385`は接続先が公開のアドレスでない事，`http=403`はCDNの拒否を表す |
| `key-request`の行が無く，`played=`が増える | 暗号化していない区間だけを再生している |
| `key-request`の後に`webkitneedkey`か`session`の行が無く，`stopped key-late` | ページが，鍵の要求に答えなかった |
| `certificate no`か`generate-request TypeError skd`があり，`stopped session` | ページが，旧式でなく標準のEMEで鍵を求めた．Araratは，証明書の設定に偽を返し，標準の形の`skd`のsessionを作成しない．前半の3回には，どちらの行も無い |
| `starts-with-request=0`と，`stopped session` | ページの渡すデータの形が，3.6節の決まり8と違う |
| `key … usable=0 code= system=`と，`stopped key-error`．`key-message`の行は無い | WebKitが，ページの証明書か初期化データを拒否した |
| `key-message`の後に，`refused net= http=` | 鍵を待つ間に，ページのPOSTが失敗した．ライセンスの拒否と数える．関係の無いPOSTの失敗でも，同じ行になる |
| `key-response`の後に，`key … usable=0` | WebKitが，鍵の応答を受け付けなかった |
| `usable=1`の後，`played=`が増えない | 鍵は届いたが，復号した音が続かない．4.1節の代わりの手段に替える |

#### WARPをつないだ時と切った時

途中で，WARPの状態を変えない．接続元のアドレスが変わると，Spotifyが追加の確認を求める可能性が上がるためである．つないだままでは，SpotifyからCloudflareのアドレスに見え，ログインで追加の確認が出る可能性がある．WARPのトンネルはブラウザのプロキシではないので，区間の取得は拒否されない見込みである（確認していない）．WARPをプロキシとして使う設定（`warp-cli settings`の`Mode`が`WarpProxy`）の時だけは，手順1の`scutil --proxy`に出る場合があり，出たら行わない．2026-12-28のこのMacは，WARPがつながっていて，`Mode`は`TunnelOnly`だった．

#### 最初の失敗で止まる仕組み

記録を付けた起動では，失敗は起動の全体で1つだけ数える．最初の失敗が起きると，記録に`stopped`の行を1つ書き，全部のSpotifyのページについて，鍵のsession，待っている要求，再生ページを終え，ページのprocessを終了させる．ownerには「This page crashed」の画面が見える．その後は，Araratを起動し直すまで，プレイリストの読み込み，CDM，鍵のsession，鍵の応答を全部拒否する．

| 失敗と数える事 | 数えない事 |
| --- | --- |
| 鍵のエラー，鍵が15秒届かない，鍵を待つ間に曲が替わるか要素が破棄される，sessionの作成か更新の失敗，4個目のsession，区間の取得の失敗，再生のエラー，WebKitの異常終了，rendererの異常終了（再生を始める前も含む），プレイリストの拒否（一覧に無いホスト，列挙に無い形，1 MiBを超える物），記録の書き込みの失敗，記録が2,000行に達した事 | ページの動きの行が示すエラー（`key-system`，`play`など．鍵のsessionの失敗は除く），鍵が使えるようになった後の曲の交替，要素の破棄，ページの移動，タブか窓を閉じた事，区間を待つ間のページの移動 |
| 鍵を待つ間に，ページが送ったPOSTがHTTPの400以上か通信のエラーで終わった事（記録の`refused`） | 同じ間のGETの失敗と，ページが自分で取り消した要求 |

ライセンスの要求はSpotifyのJavaScriptが送るので，どのPOSTがライセンスの要求かを，browserは判定できない．鍵を待つ間のPOSTの失敗は，全部ライセンスの拒否とみなす．関係の無いPOSTの失敗で止まる事もあるが，続けるよりも止める方を選ぶ．

残る限界は3つある．サイトが拒否の応答を受けて，待たずに次の要求を送ると，ページを終了させる前に次の要求が出る事がある．手元の偽のサイトでは，応答に20 msかかる条件で最大2件だった（上の「段階3の前の結果」）．ライセンスサーバーがHTTPの200で拒否を返し，サイトがその応答をCDMに渡さない時は，15秒の期限で止まる．64 KiBを超える鍵の要求か応答は，browserに届く前にBlinkが拒否するので，最初の失敗では止まらず，15秒の期限で止まる．

#### 記録に入る物

記録のファイルは，データのディレクトリの`protected-media-record.txt`である．1行に1つの出来事を，起動からのミリ秒と一緒に書く．入るのは，決めてある語，数値，真偽値と，下の一覧のホスト名だけである．知らないタグ，属性，値は，`unknown-tag`，`other-attribute`，`other`などの決まった語に変える．URLの経路とquery，鍵のURI，鍵の要求と応答の中身，例外の文は入らない．

ホスト名を読むのは，区間のURIと`EXT-X-MAP`のURIだけである．`EXT-X-BYTERANGE`と，`EXT-X-MAP`の`BYTERANGE`だけから，範囲の大きさを読む．ホスト名をそのまま書くのは，利用者によらず同じだと公開の資料で確認した次の名前と，許可するホストの一覧にある名前だけである．それ以外は，プレイリストごとに`other-host-1`から`other-host-8`までの番号に変え，残りは`more-hosts`にまとめる．アカウントごとのサブドメインとIPアドレスも，番号になる．

1. `audio-ak-spotify-com.akamaized.net`
2. `audio-ak.spotifycdn.com`
3. `audio-akp-spotify-com.akamaized.net`
4. `audio-akp.spotifycdn.com`
5. `audio-cf.spotifycdn.com`
6. `audio-fa-tls13.spotifycdn.com`
7. `audio-fa.scdn.co`
8. `audio-fa.spotifycdn.com`
9. `audio-gc.scdn.co`
10. `audio4-ak-spotify-com.akamaized.net`
11. `audio4-fa.scdn.co`
12. `heads-ak-spotify-com.akamaized.net`
13. `heads-fa-tls13.spotifycdn.com`
14. `heads-fa.scdn.co`
15. `heads4-ak-spotify-com.akamaized.net`

この一覧は記録のためだけに使い，区間の取得を許可する一覧とは別である．名前は，2026-12-28に，公開されている一覧（`abba23/spotify-adblock`の`config.toml`，`v2fly/domain-list-community`の`data/spotify`，`Isaaker/Spotify-AdsList`，`devgianlu/go-librespot`のissue 188など）から集めた．今のSpotifyが使うかは確認していない．

行は1回の起動で2,000行までである．ページの動きの行（`layer`から`webkitneedkey`までと`frame-source`）は，1つの文書で300行までで，同じ行は1秒に1回だけ書く．1行の語は24個までである．ページが同じ問い合わせを繰り返しても，2,000行を使い切って止まる事を防ぐためである．2,000行に達するか，書き込みに失敗すると，失敗として止まる．2,000行目は`stopped record-full`になる．Spotifyのプレイヤーが「This page crashed」に変わったのに記録に`stopped`の行が無い時は，記録を書けなかった時である．`AraratProtectedMediaRecord`を付けない起動では，記録する部分は作成されず，rendererからの通知も送られず，上の「最初の失敗で止まる仕組み」も働かない．ページから見える値は，どちらでも変わらない．

ページの動きを観察するために，記録の時だけ，再生と鍵のAPIの関数を，元の関数を呼ぶnativeの関数で包む．名前，引数の数，文字列にした時の形，例外は元と同じである．違いは2つある．`play()`などが返したPromiseの失敗をページが処理しない時に，`unhandledrejection`のイベントが出ない．`WebKitMediaKeys`のclassは，文字列にするとclassのソースではなく`function () { [native code] }`になる．

| 行 | 意味 |
| --- | --- |
| `started engine=…` | 記録を始めた．エンジンの版 |
| `load reload= by-page=` | プレイヤーのページを読み込んだ．読み込み直しか．ページが始めたか，ページの外で始まったか．Safariとして扱うためにAraratが読み込み直した時は，元の読み込みの値を書く |
| `document` | プレイヤーのページを，Safariとして扱う文書と判定した |
| `layer ready`，`layer missing` | その文書で，SafariのUser-Agentと`navigator.vendor`，`WebKitMediaKeys`，`ManagedMediaSource`があり，`window.chrome`が無いか |
| `devtools` | DevToolsか，同じ接続を使う道具が，その文書のページに付いている．文書ごとに1行だけである |
| `click`，`key` | 利用者の操作による，文書の中のクリックとキー．スクリプトが作ったイベントは数えない．押した物とキーの種類は書かない．iframeの中の操作は出ない |
| `play called`，`play started`，`play <エラーの名前>` | ページが`play()`を呼んだ事と，その結果 |
| `element-error <1から4>`，`source-error` | 要素の`error`の`code`．`<source>`の読み込みの失敗 |
| `element ready-<0から4> network-<0から3>` | 要素の`readyState`と`networkState`．変わった時だけ書く |
| `plays …` | 要素が読み込みを始めたURLの中身．`media-source`，`managed-media-source`，`media-source-handle`，または`blob`と型．知らない型は`other`，型の無いBlobは`none`になる |
| `blob-is-playlist yes`，`no` | 要素が読み込んだBlobが，`#EXTM3U`で始まるか．中身は書かない |
| `source-object set`，`source-object <エラーの名前>`と，物の種類 | `srcObject`への代入の結果 |
| `media-source sourceopen`，`sourceended`，`sourceclose`（`managed-media-source`も同じ） | MediaSourceに届いたイベント |
| `encrypted <種類>`，`webkitneedkey` | 要素に届いた鍵の要求のイベント |
| `can-play <答え> <型>`，`type-supported <yes，no> <型> <コーデック>` | `canPlayType`と，`MediaSource.isTypeSupported`への問い合わせ |
| `source-buffer added`，`source-buffer <エラーの名前>`と型 | `addSourceBuffer`の結果 |
| `key-system granted`，`key-system <エラーの名前>`と，鍵の方式，初期化データの種類，型 | `requestMediaKeySystemAccess`の答え．`none`は，ページが種類を書かなかった事を表す |
| `decoding-info yes`，`no`と，鍵の方式，初期化データの種類，型 | 鍵の方式を付けた`mediaCapabilities.decodingInfo`の答え |
| `create-keys`，`certificate`，`generate-request` | 標準のEMEの，MediaKeysの作成，証明書の設定，鍵の要求の結果．旧式のAPIも内部で標準のEMEを使うので，`webkit-keys made`の後に`create-keys made`が，`createSession`の後に`generate-request`が出る |
| `webkit-keys made`，`webkit-keys-type`，`webkit-session made` | 旧式の`WebKitMediaKeys`の作成，`isTypeSupported`の答え，`createSession`の結果 |
| `webkit-set-keys set`，`set-keys set` | 要素への，旧式と標準のMediaKeysの設定の結果．`none`は，外した事を表す |
| `session made` | 標準のEMEの`createSession`の結果．旧式のAPIも内部で使う |
| `frame-source …` | iframeの中の要素に設定されたURLの種類．語は`source`と同じである |
| `page-full` | この文書のページの行が300行に達した．後の行は書かれない |
| `source hls-data`，`other-data`，`blob`，`http`，`other` | トップの文書のページが要素に設定したURLの種類．`while-playing=1`は，そのページの曲が鳴っている間に設定された事を表す．ownerが曲を送っていなければ，サイトの先読みである（2.2節） |
| `playlist characters= lines= largest-range=`，`playlist-line`，`playlist-host` | プレイリストの大きさ，タグと属性の形ごとの数，ホストごとの数．`playlist undecodable`は，デコードできなかった事を表す |
| `playlist accepted=` | 4.1節の検査を通ったか |
| `segment whole= net= http= bytes=` | 区間を渡したか，Chromiumのネットワークのエラーの番号，HTTPの状態の番号，バイト数 |
| `key-request`，`session … starts-with-request=`，`key-message`，`key-response` | 鍵の要求の番号とバイト数．`createSession`のデータが，その要求の初期化データで始まるか（3.6節の決まり8）．ライセンスの要求がページに届いたか．応答がページから届いたか |
| `refused net= http=` | 鍵を待つ間に，ページのPOSTが失敗した．エラーの番号と，HTTPの状態の番号 |
| `key … usable= code= system=` | 鍵が使える状態になったか．WebKitのエラーの番号 |
| `state playing= second= played=` | 再生の開始と停止，鳴った時間の10秒ごと．`second=`は曲の中の位置，`played=`はその再生で実際に進んだ秒数で，シークと一時停止の分は入らない |
| `ended closed`，`replaced`，`left`，`off` | 要素の破棄，曲の交替，ページの移動かタブを閉じた事，機能の停止．失敗ではない |
| `stopped …` | 最初の失敗．1回の起動に1つだけである．`key-late`（15秒），`key-error`，`key-abandoned`（鍵を待つ間に曲か要素が無くなった），`refused`，`session`，`session-limit`，`update`，`playlist`，`segment`，`webkit-error`，`webkit-ended`，`renderer-ended`，`page-late`，`page-queue`，`page-message`，`record-full`，`record-unwritten` |

#### ログインが残らない理由（コードを読んだ結果）

同じデータのディレクトリで起動し直した時に，ログインが残らない理由がAraratの側にあるかを，コードで調べた．動かしていない．直していない．

| 候補 | 結果 | 根拠 |
| --- | --- | --- |
| `--use-mock-keychain`で，保存したCookieを次の起動で復号できない | 原因ではない．鍵の元になる値は，いつも同じ固定の文字列である．次の起動でも復号できる | `components/os_crypt/async/browser/keychain_key_provider.mm`，`crypto/apple/fake_keychain_v2.mm`の`kPassword` |
| 期限の無いCookie（session cookie）が，起動の時に消える | 原因になりうる．Araratは，Chromiumの起動の設定（`restore_on_startup`）を，いつも`DEFAULT`に固定する．この値の時，Chromiumは，前回が異常終了でなければ，起動の時に，期限の無いCookieを全部消す．Araratの設定の「When Ararat opens」で，前の窓を復元する方を選んでも同じである | `ararat_window_host.mm`の`PinStartupPref`，`profile_impl.cc`の`ShouldRestoreOldSessionCookies`，`sqlite_persistent_cookie_store.cc`の`DeleteSessionCookiesOnStartup` |
| 期限のあるCookieが，保存の前に失われる | 可能性は低い．Chromiumは，30秒ごとか，変更が512件たまるごとに書き，普通に終了する時にも書く．強制終了では，最後の30秒までの分が失われる | `sqlite_persistent_cookie_store.cc`の`BatchOperation` |
| 記録を付けた起動が，前の窓を復元しない | 原因ではない．Swiftの側で，開く窓を決めるだけで，Cookieにも，Chromiumの起動の設定にも触らない | `LaunchPlan.swift` |
| ログインの画面と，再生のページで，User-Agentが違う（5.3節の差の3） | 分からない．Spotifyのサーバーの判断なので，コードからは決まらない | — |

したがって，Spotifyがログインを期限の無いCookieに入れていれば，Araratを起動し直すたびにログインが切れる．期限があるかは，接続していないので分からない．Spotifyのログインの画面に，ログインを保持する選択があれば，それを選ぶと期限が付く見込みである（確認していない）．

前の窓を復元する設定のChromeは，期限の無いCookieを残す．Araratの動作はこれと違うので，Spotifyに限らず，ほかのサイトのログインにも関わる．直すかどうかは，この設計とは別に決める．

#### 消した後に残る物

| 物 | どうなるか |
| --- | --- |
| Spotifyのログイン，ページのデータ，スペースとタブ，設定，記録 | `T`の中にあり，手順8で消える |
| WebKitの側のデータ | 非永続のdata storeなので，Araratの終了と一緒に消える |
| macOSの診断とシステムの記録，`/private/var/folders`の一時ファイル | `T`の外にあり，残る場合がある．中にSpotifyの情報が入らないかは確認していない |
| Spotifyの側のログインと，端末の一覧 | ログインは手順7で切る．端末の一覧に，確認で使った端末が残る場合がある |

### 段階6の合格条件

| 検査 | 合格条件 |
| --- | --- |
| 1時間 | 意図しない停止が0回である．閉じたsessionと未完了の要求が増え続けない．CDMとsessionの数を記録する |
| 曲送り | 10曲を続けて送り，最後の曲だけが再生される |
| 4.2節の状態 | 表の各行で，音が続く．止まる行があれば，4.2節の順に構成を替える |
| クラッシュ | rendererとWebKitのそれぞれで，再生中に終了させる．読み込み直すと再生できる |
| アカウント | 追加の確認と制限が出ない |

### 検査の時の接続先

段階1の検査は，エンジンのbrowser test（`//ararat/core:protected_media_browser_tests`）で行い，`--host-resolver-rules`で全部のホストの443番を手元のサーバーに向ける．製品に，一覧のホストの向き先を替える切り替えは加えていない．`src`で次を実行する．

```sh
autoninja -C out/Ararat ararat/core:protected_media_unittests ararat/core:protected_media_browser_tests
out/Ararat/protected_media_unittests
out/Ararat/protected_media_browser_tests
```

「設定が無効の時と同じ」は，`PRE_`の付いた検査が，機能を無効にしたbrowserで同じページの値を記録し，次の検査が，有効にしたbrowserの値と比べる形で確認する．検査のbrowserは，GPUの処理を同じprocessで動かす（`--in-process-gpu`）．検査用のバイナリでは別processのGPUが応答せず，AACの対応の問い合わせがrendererを止めるためである．

段階2の検査も，同じbrowser testで，本物の再生ページを使って行う（`ararat_protected_media_webkit_browsertest.mm`）．実際のSpotifyには接続しない．区間は，手元のサーバーの検査用のホスト（`media.example`）から取得する．許可するメディアのホストと，接続先が公開のアドレスである事の確認（4.1節の6）は，検査のコードが`GetProtectedMediaSources()`で替える．確認そのものの検査（段階2の「手元のアドレスとプロキシ」）では，外さない．製品の値は，`audio-ak.spotifycdn.com`だけの一覧と，公開のアドレスだけであり，替える起動の引数は無い．製品の値のままの検査（`ProtectedMediaOnePlayTest`）では，そのホスト名を手元のサーバーに向け，Chromiumのbrowser testの既定の設定（127.0.0.1を公開のアドレスとして扱う）を使う．素材は，検査のコードが組み立てる無音のAACである．browserはheadlessで動かし，窓を画面に出さない．

## 8. 検査と保守

### 8.1 自動の検査で確認できる所と，ownerの手での確認が必要な所

| 対象 | 自動の検査 | ownerの手 |
| --- | --- | --- |
| 対象の判定，プレイリストの検査と再構成，上限，demuxerの初期化，世代とsessionの状態 | エンジンのunit test（`//ararat/core:protected_media_unittests`） | 不要 |
| User-Agent，Safariの層，一覧の外で変わらない事，転送の扱い | エンジンのbrowser test（`//ararat/core:protected_media_browser_tests`．手元のサーバー．段階1は偽の再生ページ，段階2は本物の再生ページ）．`--ararat-check`にしない理由は，偽の再生ページと，検査用のWidevineの登録を，製品のバイナリに入れないためである | 不要 |
| 暗号化していないHLSの再生，シーク，消音，media card，WebKitの終了からの回復，タブと窓とプロファイルとbrowserの終了，WebKitから手元のサーバーへの接続が0件である事 | 同じbrowser testを，ホストのMacで流す．判定は，再生ページの時刻と，手元のサーバーの記録で行う．Chromiumの要素の時刻だけでは判定しない（3.8節） | 不要 |
| 閲覧データの消去，プロファイルの削除 | 使い捨てのVMで，既存のProfile deletionの検査（`docs/vm-checks.md`）と3.7節の`media-store`の検査を行う | 不要 |
| 通知の文と設定の画面 | 既存の検査（`macos/Sources/Ararat/ToastsCheck.swift`，`SiteControlsCheck.swift`，`SettingsScreenCheck.swift`）に加える | 不要 |
| FairPlayの鍵の取得，Spotifyの実際の再生，アカウントへの影響，端末の識別の消去 | できない．アカウントとライセンスサーバーが必要である．VMではFairPlayが動かない見込みである | 必要（段階3，段階4，段階6） |
| スリープ，メディアキー，Now Playing，App Nap，外部ディスプレイ | できない | 必要（段階2，段階6） |
| 1時間の連続の再生 | 手元の無音のAACで，停止，時刻の差，メモリの増加を計測する | Spotifyでの再生は必要（段階6） |

#### 段階6の前に手元で行う安定性の検査

エンジンの開発者は，段階2と同じ手元のHTTPSサーバーで，音の再生が止まる条件と，曲を替えても残る処理を調べる．`ararat_protected_media_stability_browsertest.mm`は，タブの音声要素に`blob:`のHLSを指定する．検査中はプロキシを使わず，443番への接続先をすべて手元のサーバーに指定する．配信サイトへの接続とログインは不要である．

7節の手順で`protected_media_browser_tests`をビルドした後，Araratのworktreeで次を実行する．`src`には，ビルドに使ったChromiumのソースディレクトリを指定する．

```sh
src=/Volumes/PRO-G40/chromium-build-drm/src
mkdir -p "$PWD/.scratch"
out=$(mktemp -d "$PWD/.scratch/audio.XXXXXXXX")
mkdir "$out/home"
CFFIXED_USER_HOME="$out/home" "$src/out/Ararat/protected_media_browser_tests" \
  --use-mock-keychain --run-manual --test-launcher-jobs=1 \
  --test-launcher-retry-limit=0 --test-launcher-timeout=4500000 \
  --test-launcher-print-test-stdio=always \
  --gtest_filter='ProtectedMediaStabilityTest.*:ProtectedMediaRecoveryTest.*' \
  --stability-csv-dir="$out" --stability-seconds=3600 \
  --stability-skips=100 --stability-rotations=100
```

時間と回数の指定を省くと，連続再生は30秒，`RepeatedSkips`と鍵の交替は各5回，残りの手動の曲送りは各10回になる．指定できる範囲は6〜3,600秒，各1〜1,000回である．`--run-manual`を外すと，要素の回収，再生の再開，異常からの復帰を検査する．

| 検査 | 操作と判定 |
| --- | --- |
| `ProtectedMediaStabilityTest.MANUAL_ContinuousPlayback` | 1時間の検査では，再生60秒ごとに，タブを隠す，12秒進める，12秒戻す，240秒シークする（前後交互），0.5秒停止して再開する，タブを表示する操作を順に繰り返す．通常再生中にWebKitの再生速度が0になる，1秒間に時刻が0.5秒未満しか進まない，タブが再生中の扱いから外れる，のいずれかを停止とする．停止は0回，報告の最大間隔は2秒以内，要素との時刻の差は最大1秒以内を合格とする（3.8節，段階2の結果）．シークと一時停止を含めた報告の最大間隔も別に記録する |
| `ProtectedMediaStabilityTest.ReleasesReplacedTracks` | ページが停止操作をせずに2回曲を送る．GC後に以前の要素が0個で，factory，demuxer，音声rendererが各1個である事を確認する |
| `ProtectedMediaStabilityTest.ResumesReplacedTrack` | 12秒まで進めた曲と別の曲を交互に再生する．一時停止の通知と，停止位置，指定した6秒，先頭からの再開を確認する．再開直後に音源を替えて`load()`した場合は，タブとWebKitの両方で新しい曲が先頭から始まる |
| `ProtectedMediaStabilityTest.MANUAL_RepeatedSkips` | 曲の冒頭，中間，終了1.5秒前，区間の取得中，鍵の要求後の順に曲を送る．WebKit側では前の要素が停止して音源が外れた事を確認する．タブ側では前のblob URLを失効させ，要素への強参照を削除する．各GC後の件数を下の基準で判定し，最後の曲だけが遅延応答の到着後も進む事を確認する |
| `ProtectedMediaStabilityTest.MANUAL_ReleasedSkips` | 上と同じ操作で，タブ側の前の要素も毎回停止し，音源を外す．再生中は再生ページ，ホスト接続，playerが各1，CDM，session，未完了の要求，鍵の要求とタイマー，取得中の区間は各0に戻る事を確認する |
| `ProtectedMediaStabilityTest.MANUAL_PlainAudioSkips` | 保護対象外の文書で，同じ初期化区間と同じ数の無音AAC区間を連結し，MP4のblobを通常の音声要素で再生する．停止とシークは`ReleasedSkips`と同じである．区間の取得と鍵の要求は発生しないため，この2回はメタデータ取得後に曲を送る |
| `ProtectedMediaRecoveryTest.*` | 再生開始後にWebContentを終了させる（`WebContentExit`）．ほかの3件では，230秒へシークし，区間1件の応答を3秒遅らせる（`DelayedSegment`），503を返す（`FailedSegment`），応答前に接続を閉じる（`ServerDisconnect`）．遅延時は自動で，エラー時は同じ音声要素の再読み込みと再生を1回実行して，再生に戻るかと所要時間を記録する |
| `ProtectedMediaStabilityTest.MANUAL_KeyRotationCounts` | `KeysGoThereAndBack`と同じ偽の再生ページで，次の鍵が使えるたびに前のsessionを閉じる．交替後は再生ページ，CDM，sessionが各1，未完了の要求とタイマーが0で，最後のsessionを閉じるとsessionが0になる事だけを確認する |

連続再生と曲送りの最後に，別の文書を開き，再生ページが残っていない事を確認する．ブラウザが保持する件数は`ararat_protected_media_test_counts.cc`で取得する．このファイルだけに`-fno-access-control`を指定して，製品のクラスに検査用の関数を追加せずに件数を読む．

手元には本物の証明書と鍵が無い．曲送りの鍵待ちは`webkitneedkey`までで，ライセンスの応答待ち，実際の鍵の交替と復号，スピーカーからの出力は確認できない．この検査に合格しても，7節の段階6の判定は残る．

#### 曲送りでタブのrendererに残るメモリ（TASK-316）

2026-12-29の手元の検査では，曲送り500回でrendererのphysical footprintが16.95 MiBから58.02 MiBに増えた．後半の傾きは500回の検査で0.0719 MiB/回，100回で0.0810 MiB/回だった．連続再生の約67分間では19.22 MiBから18.17 MiBに変化した．当時のCSVにはGCの回数とrendererのオブジェクト数がないため，増加分のうち何が回収可能かは未確認である．

修正前の追加計測では，500回の曲送りで25回ごとにGCを実行した．`skips-8506.csv`の20回の`after_gc`すべてで，`old_unpaused`は曲送りの回数と一致し，`factories`と`demuxers`はそれぞれ1個多かった．最後は500，501，501で，500個のうち200個は`NETWORK_LOADING`だった．前の要素を停止して音源を外すと0，1，1に戻った（`released-42730.csv`）．後半の傾きはそれぞれ0.0653，0.00155 MiB/回で，通常の音声要素では0.00156 MiB/回だった（`plain-95270.csv`）．

修正前の`ProtectedMediaPlayer::End("replaced")`は`OnError`を送っていた．`ProtectedMediaDemuxer::OnError`は一度でも再生可能になれば`PIPELINE_ERROR_DECODE`，それ以外は`DEMUXER_ERROR_COULD_NOT_OPEN`を返す．`WebMediaPlayerImpl::OnError`がこれをデコードエラーか形式エラーに変換し，Blinkの`HTMLMediaElement::MediaLoadingFailed`が次のように処理する．表は`play()`を呼び，まだ停止も自然終了もしていない要素について，Chromium 159のコードから求めた状態である．CSVでは`error`と`readyState`を計測していない．

| 交替時の状態 | 交替後の`readyState` | `networkState` | `error`とイベント |
| --- | --- | --- | --- |
| 再生可能になった後 | 直前の値を維持．通常再生中は`HAVE_ENOUGH_DATA` | `NETWORK_IDLE` | `MediaEngineError`が`MEDIA_ERR_DECODE`を設定し，要素に`error`を送る |
| メタデータ取得後，最初の再生を待つ`<source>` | 直前の値を維持 | 直前の値を維持．読み込み中なら`NETWORK_LOADING` | 形式エラーの処理対象から外れるため，`error`は`null`のまま．`error`イベントは発生しない |
| メタデータ取得前，候補が1個の`<source>` | `HAVE_NOTHING` | `NETWORK_NO_SOURCE` | `WaitForSourceChange`で次の候補を待つ．要素の`error`は`null`のまま，`<source>`に`error`を送る |
| 最初の再生を待つ`src`属性 | 直前の値を維持 | `NETWORK_NO_SOURCE` | `NoneSupported`が`MEDIA_ERR_SRC_NOT_SUPPORTED`を設定し，要素に`error`を送る．待機中の`play()`は`NotSupportedError`で拒否される |

いずれも`paused=false`，`ended=false`のままで，`pause`と`ended`は発生しない．`StoppedDueToErrors()`は，メタデータ取得後にエラーがあり，現在位置がシーク可能な範囲外の場合だけ真になる．このため，現在位置が範囲内にある曲はエラー後も`CouldPlayIfEnoughData()`が真になり，`HasPendingActivityInternal()`が要素を保持する．

修正後は交替の通知を受けたプレイヤーの弱参照を使い，タブのメインスレッドで`HTMLMediaElement::OnHlsPlayerReplaced`を呼ぶ．`PauseInternal`で一時停止し，シークと読み込みを終了して`HAVE_NOTHING`，`NETWORK_IDLE`にする．既に一時停止中なら`pause`を重ねて送らない．同じ要素が別の音源を読み込んでいれば，前のプレイヤーの弱参照は無効である．再開時には元の音源を再度読み込むため，blob URLは有効な状態で保持する必要がある．

再生を譲った要素では，停止位置を`default_playback_start_position_`に保存し，公式の再生位置を0に戻す．Blinkは開始位置が0のときに公式の再生位置を返すため，ここに停止位置を残すと，`currentTime = 0`を指定しても停止位置から再開してしまう．メタデータを取得する前に音源を替えた場合は，交替で保存した開始位置だけを破棄する．通常の音声・動画要素で読み込み前に指定した開始位置は維持する．

段階3での1曲の再生順は，手元のサーバーを使う`ProtectedMediaOnePlayTest.RecordsItFromPressToQuit`で検査する．`WrongPressesLeaveItJudged`では，次のプレイリストの受理，前の曲の`ended replaced`，次の曲の鍵が使える状態への移行をこの順に確認する．鍵を待つ間の交替は従来どおり`stopped key-abandoned`になる．

次の表のAraratのファイルは`engine/ararat/`，BlinkのファイルはChromiumの`third_party/blink/renderer/`からの相対パスである．

| 保持する箇所 | 確認する内容 |
| --- | --- |
| 検査ページの`ararat_protected_media_webkit_browsertest.mm`の`PlayBlob`，`ararat_protected_media_stability_browsertest.mm`の`RepeatSkips` | 文書ツリーの外に作成した要素にイベント履歴`seen`，リスナー，blob URLと子の`source`がある．URLの失効と強参照の削除に加えて，`pause()`，`source`と`src`の削除，`load()`を実行した時の差を計測する |
| Blinkの`core/html/media/html_media_element.cc`の`HasPendingActivityInternal`，`platform/bindings/active_script_wrappable_manager.cc:27–42` | Blinkは読み込み，再生の継続可能性，シーク，未配信のイベントを検査し，該当する要素を保持する．交替時のプレイヤーの破棄は`ResetMediaPlayerAndMediaSource`，再開は`StartDeferredLoad`で行う |
| Safariの層の`ararat_safari_page.inc:116,148–159,195–225,259–310,405` | 要素とsessionの対応には`WeakMap`，転送済みのイベントと要素には`WeakSet`を使う．未消費の要求を保持する配列は最大64件である．5回に1回の鍵待ちだけでは320回を超えて件数が増え続ける説明にならない |
| `ararat_protected_media_renderer.cc:176,231,283–333` | 鍵方式のラッパーとCDM factoryを数える．曲送りは`webkitneedkey`までで，`MojoCdm`を作る操作はない．Blinkの`MediaKeys`と`MediaKeySession`，browserのCDMとsessionの数も確認する |
| `ararat_protected_media_renderer.cc:128–167,336–397,432–444`，`ararat_protected_media_audio_renderer.cc:21–35` | フレームは最後の`PlaylistReader`を1個保持する．factoryと音声rendererからdemuxerへの参照は弱参照である．playerごとのfactory，demuxer，音声rendererを別々に数える |
| `ararat_protected_media_host.cc`の`CreatePlayer`，`ararat_protected_media_player.cc`の`End`，`ararat_protected_media_demuxer.cc`の`OnReplaced` | browserはシークの失敗がデコードエラーとして届くのを防ぐため，未完了の要求を終了する前に操作用のMojo接続を閉じる．demuxerは交替を受信すると通知用の接続を閉じる．実際の障害は従来どおり`OnError`で処理する |

##### 実行手順

検査に使うworktreeのChromiumのpatchと`engine/ararat/`をビルドに反映し，そのworktreeから次を実行する．最初の実行では，曲送りの途中にGCを要求しない．2回目は25回ごとに要求する．5種類の操作が一巡して次の曲が再生中の時に計測するため，`--stability-gc-every`には0または5の倍数を指定する．既定は`RepeatedSkips`で0，残りは5である．

```sh
src=/Volumes/PRO-G40/chromium-build-drm/src
mkdir -p "$PWD/.scratch"
out=$(mktemp -d "$PWD/.scratch/skip-memory.XXXXXXXX")
for every in 0 25
do
  mkdir -p "$out/$every/home"
  CFFIXED_USER_HOME="$out/$every/home" "$src/out/Ararat/protected_media_browser_tests" \
    --use-mock-keychain --run-manual --test-launcher-jobs=1 \
    --test-launcher-retry-limit=0 --test-launcher-timeout=1200000 \
    --test-launcher-print-test-stdio=always \
    --gtest_filter='ProtectedMediaStabilityTest.MANUAL_*Skips' \
    --stability-skips=500 --stability-gc-every="$every" \
    --stability-csv-dir="$out/$every"
done
```

`skips-*.csv`は元の手順，`released-*.csv`はタブでも音源を外した場合，`plain-*.csv`は通常の音声要素の結果である．1秒ごとの`tick`では，経過時間，曲送りの回数，各プロセスのphysical footprint（`proc_pid_rusage`のバイト数），browserの件数を記録する．通常の音声要素ではWebKitの2列を0とする．それ以外でPIDの特定や計測に失敗した場合は検査を失敗とする．鍵の内容，URL，アカウント情報は記録しない．

各CSVの`start`は1曲目の再生中を表す．`before_gc`，`after_v8`，`after_gc`の順に，同じ曲の再生中に測定する．検査は`--js-flags=--expose-gc`を指定し，非同期のmajor GCを待ってから，rendererの別のタスクで`blink::WebHeap::CollectAllGarbageForTesting()`を実行する（`ararat_protected_media_renderer_test_counts.cc:31–55`）．Blinkの既定はスタックにヒープへのポインタがない状態でのprecise GCである（`platform/heap/thread_state.h:120–121`）．V8とBlinkはヒープを連携して回収するため，2段階の差から言語別の解放量は求められない．

最後に，残っている全要素と再生中の要素から音源を外す．同じ文書でGC前，V8のGC後，BlinkのGC後を順に`stopped`，`stopped_v8`，`unloaded`として記録してからページを移動する．

| 比較する値 | 結果の読み方 |
| --- | --- |
| 途中のGC要求がない場合の`major_gcs` | `start`から最後の`before_gc`まで同じなら，計測中にmajor GCは完了していない．増えていれば，major GCが一度も起きなかったという仮説を棄却できる |
| `old_start`，`old_middle`，`old_end`，`old_fetch`，`old_key` | 各操作で交替した後も`WeakRef`から参照できる要素数である．元の手順だけでGC後も残り，音源を外すと0になれば，タブ側の要素の状態に依存する．`old_unpaused`（未停止かつ未終了），`old_loading`，`old_seeking`は重複し得る |
| `v8_bytes`，`blink_bytes`，`renderer_bytes` | GC後に使用中の両ヒープと件数が戻り，定期的なGCで傾きも消えれば，回収時期で説明できる．ヒープだけが戻る場合は，アロケータの予約分やネイティブの確保分も調べる |
| `released`と`plain`の`after_gc` | 両方で同程度の増加が続き，Araratの件数が戻れば，Chromiumの共通処理を調べる．保護対象だけで増え，古い要素が0でもAraratの件数が増えれば，増えたクラスの所有者を調べる．件数が同じでも，個々のオブジェクトが保持するバイト数の増加は否定できない |

##### 合否の判定

3件とも，各`after_gc`で古い要素の5列，`old_unpaused`，`old_loading`，`old_seeking`，`media_keys`，`media_sessions`がすべて0である事を合格条件とする．`factories`，`demuxers`，`renderers`は`RepeatedSkips`と`ReleasedSkips`で各1，`PlainAudioSkips`で各0とする．`unloaded`ではこれらがすべて0で，`readers`，`key_systems`，`cdm_factories`が`start`以下である事を確認する．

曲送りの総数を`N`とする．`ReleasedSkips`と`PlainAudioSkips`で100回以上送り，途中でGCを要求する場合は，間隔を`N / 10`以下にする．`after_gc`のうち，完了回数`x`が`N / 2`以上の5点以上を使う．`y`は`renderer_bytes / 1048576`（MiB），`x̄`と`ȳ`は各変数の平均である．

```text
b = Σ((x − x̄)(y − ȳ)) / Σ((x − x̄)²)
b ≤ 15 / max(250, N / 2)  MiB/回
```

検査は最小二乗法で求めた傾き`b`をこの上限と比較する（`ProtectedMediaStabilityTest::CheckSlope`）．旧案の0.3 MiB/回では今回の増加を検出できない．後半の増加量の予算15 MiBを500回の検査に合わせ，100〜500回では0.06 MiB/回，1,000回では0.03 MiB/回を暫定の上限とした．短い検査と終了時だけGCを要求する検査では件数を判定する．連続再生は従来どおり`playback-*.csv`の後半で経過時間を分に換算し，各プロセスの傾きを0.5 MiB/分と比較する．こちらは参考値で，自動判定には使わない．

### 8.2 保守の見積もり

| 時 | 確認する物 |
| --- | --- |
| Chromiumの更新のたび | 5つのpatch（21ファイル）が適用できるか．unit testと2つの検査．先行のレビューの計数では，同じ経路のCompassのpatch 21ファイルのうち，156から157で6ファイル，157から158で9ファイルに上流の変更があった．変更があったファイルの数であり，適用できなかった数ではない |
| Chromiumの更新のたび（検査） | 初期化データの種類を並べる`switch`が増えていないか．Araratは警告をエラーにしない（`engine/args.gn:14`）ので，buildでは分からない．`skd`を，`encrypted`の種類の文字列，CDMへの変換，sessionの作成の3か所で往復させるunit testを持つ |
| Chromiumの更新のたび（手） | `DemuxerManager`のHLSの分岐，`MediaFactory`のfactoryの作成，`RunScriptsAtDocumentStart`の位置，3.4節の呼び出しの順 |
| macOSの更新のたび | 暗号化していないHLSの検査．`loadSimulatedRequest`の安全なcontext，画面に出さない窓での再生，独自のschemeでの区間の受け渡し，content rule listでの遮断 |
| Safariのメジャーバージョンの更新 | User-Agentの文字列．今はCompassと同じ`Version/26.1`である |
| Spotifyの変更 | 検出できない．プレイリストに列挙に無いタグが増えた時は，「想定していない形式」の表示で分かる．止まった時は，設定の切り替えで元の動作に戻せる |
| Previewのたび | ownerのアカウントで1曲．自動にはできない |

Compassの実装は2026-11-30に入り，Chromiumのメジャーバージョンの更新を一度も越えていない．この方式が更新を越えた実績は，Compassにも無い．

## 9. ライセンス

CompassはBSD-3-Clauseで，GPL-3.0のこのrepoで再利用できる．`AGENTS.md`の決まりに従う．

`third_party/compass/`に置く物は，Compassの`LICENSE`（commit 647cb87eのもの）である．Compassに`NOTICE`は無い．BSD-3-Clauseは，バイナリの配布にも著作権の表示を求めるので，ほかの再利用元と同じく，アプリに同梱し，設定の「Acknowledgements」に出す．

Compassのコードを写す，または元にして書き直すファイルは次のとおりである．各ファイルの先頭に，Compassの著作権の表示（`Copyright 2026 The Compass Authors`）とBSD-3-Clauseである事，元のファイル名，変更の内容を書く．

| Araratのファイル | 元のCompassのファイル |
| --- | --- |
| `ararat_protected_media.mojom` | `media/webkit/public/mojom/webkit_player.mojom` |
| `ararat_protected_media_sites.{h,cc}` | `media/webkit/common/webkit_player_features.{h,cc}` |
| `ararat_protected_media_user_agent.{h,cc}` | `media/webkit/browser/present_as_user_agent.{h,cc}` |
| `ararat_protected_media_host.{h,cc}` | `media/webkit/browser/webkit_player_factory_impl.{h,cc}` |
| `ararat_protected_media_player.{h,cc}` | `media/webkit/browser/webkit_player_impl.{h,cc}` |
| `ararat_protected_media_cdm.{h,cc}` | `media/webkit/browser/webkit_cdm.{h,cc}` |
| `ararat_protected_media_page.{h,mm,inc}` | `media/webkit/browser/webkit_player_page.{h,mm}`，`webkit_player.html` |
| `ararat_protected_media_renderer.{h,cc}` | `media/webkit/renderer/webkit_renderer_hooks.{h,cc}`，`safari_page.{h,cc}`，`webkit_cdm_factory.{h,cc}`，`fairplay_key_system_info.{h,cc}` |
| `ararat_protected_media_demuxer.{h,cc}`，`ararat_protected_media_renderer_unittest.cc` | `media/webkit/renderer/webkit_url_demuxer.{h,cc}`，`webkit_mse_relay.{h,cc}`，`webkit_url_demuxer_unittest.cc` |
| `ararat_protected_media_audio_renderer.{h,cc}` | `media/webkit/renderer/webkit_renderer.{h,cc}` |
| `ararat_safari_page.inc` | `media/webkit/renderer/safari_page.js` |
| `protected-media-skd-init-data.patch`，`protected-media-hls-demuxer-hook.patch` | `patches/media-base-eme_constants.*.patch`，`patches/media-cdm-cdm_type_conversion.cc.patch`，`patches/components-cdm-renderer-external_clear_key_key_system_info.cc.patch`，`patches/third_party-blink-renderer-platform-media-web_content_decryption_module_session_impl.cc.patch`，`patches/media-filters-demuxer_manager.*.patch` |

`ararat_protected_media_playlist.{h,cc}`，`ararat_protected_media_data.{h,mm}`と，残りの2つのpatchは新規である．patchは，`engine/patches/README.md`の決まりどおり，先頭の行に，再利用した元と著作権の表示を書く．

Compassの名前，ロゴ，アイコン，文言は写さない．Compassの検査用のメディア（`media/webkit/test/data/`）は使わず，検査用のHLSは自分で作成する．

## ownerが決める事

**2026-12-29の決定**: 1は無効で出す．2は曲を再生するページだけ．3は当初は再生しない．5は受け入れる．8は最初は再生しない．段階4以降へ進む．Stableに出すのは，段階6（1時間の再生，10曲の曲送り，再起動の後の再生，クラッシュからの復帰）をPreviewで合格した後とする．段階6の再生は，その時にownerへ改めて聞いてから行う．

段階3（Spotifyでの最初の確認）の前に決める必要があるのは，6，7，9だけである．残りは，その段階の結果を見てから決められる．

| 番号 | 決める事 | 選択肢 | 選ぶと利用者の使い心地がどう変わるか | 勧め |
| --- | --- | --- | --- | --- |
| 1 | この機能を，最初から有効にして出すか | 有効で出す，無効で出す | 有効で出すと，何もしなくてもAraratでSpotifyの曲が再生される．無効で出すと，設定で有効にした人だけが再生でき，ほかの人のSpotifyは今のまま（再生できない）である | 無効で出す．Previewで数回の確認が済んでから，有効にするかを改めて決める |
| 2 | Spotifyに，AraratをSafariとして見せる範囲 | 曲を再生するページだけ，Spotifyの全部のページ（ログインを含む） | 再生するページだけにすると，ログインは今までどおりAraratとして行い，ログインの直後に再生のページが1回読み込み直される事がある．全部にすると，読み込み直しは無くなるが，ログインもSafariとして行う | 再生するページだけ．段階3でログインか再生が拒否された時に，広げるかを改めて決める |
| 3 | プライベートウィンドウでSpotifyを再生するか | 再生しない，再生する | 再生しない場合，プライベートウィンドウのSpotifyは今のまま（再生できない）である．再生する場合，窓を開くたびに，Spotifyに新しい端末として登録される可能性がある | 当初は再生しない |
| 4 | 広告ブロックなどの拡張機能が，曲のデータの通信を止められないと分かった場合 | — | 段階2の検査で，止められると分かった．今までのサイトと同じ動作である | 決める必要は無い |
| 5 | 閲覧データを「直近の1時間」などの期間で消した時に，Spotifyの再生用のデータを全部消す事 | 受け入れる，期間どおりに消せる方法が見つかるまでこの機能を出さない | 受け入れると，期間で消した時にも，次の再生でSpotifyに新しい端末として登録され直す可能性がある．利用者の操作は増えない | 受け入れる．消し残すより，多く消す方を選ぶ |
| 6 | 確認のためだけに使うSpotifyのアカウントを用意するか | 用意する，用意しない | 用意すると，確認の途中で制限が出ても，普段の利用に影響しない．用意しなければ，段階3は行わない．普段使いのアカウントは使わない | 用意する |
| 7 | Spotifyの利用規約を読んだ上で，この確認を進めるか | 進める，進めない | 規約がこの使い方を認めていない場合，確認に使ったアカウントが止められる可能性がある | 規約の本文を読んでから決める．この文書は規約の解釈をしていない |
| 8 | プロキシを使うプロファイルで，Spotifyを再生するか | 再生しない，再生する | 再生しない場合，プロキシを設定したプロファイルのSpotifyは今のまま（再生できない）で，理由が表示される．再生する場合，プロキシを使っていても再生できるが，曲のデータの接続先が手元や社内の機器でない事を，Araratは確認できない | 最初は再生しない．段階3の結果と，プロキシを使う利用者の求めを見て，改めて決める |
| 9 | 段階3の間，WARPをつないだままにするか | つないだまま，切る | つないだままにすると，Spotifyからは普段と違うアドレスからのログインに見え，追加の確認が出る可能性がある．出たら，その回で終わりになる．切ると，その可能性は下がるが，Mac全体でWARPが切れ，普段のユーザーで動いているagentの通信も，その間はWARPを通らない | つないだまま．普段の状態を変えずに済む |

段階3は，プロキシを使わない接続で行う．プロキシが必要な接続では行わない（「段階3の手順」の2）．
