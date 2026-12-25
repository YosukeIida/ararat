# AraratのリンクPeek

[英語版](peek.md) · [操作できるモック](peek/index.html)

[機能差分4](yab-feature-gap.md#gaps-worth-building-ranked)の設計．オーナーは2026年12月6日（JST）に初回リリースの挙動を決めた．リンク先を現在のページに重ねて表示する．Peekを閉じると元のページにフォーカスが戻る．**Open as Tab**を押すと，表示中のページがTodayの先頭に移り，選択される．

## ArcとYabの挙動

公開資料の参照日は2026年12月5日（JST）．Arcの計測値はCraが公開した記録から採った．手元ではアプリのバンドルにある `Info.plist` のみを読み，Arc 1.176.1（92241）とYab 0.59.0（202612050044）がインストールされていることを確認した．オーナーのブラウザデータから隔離して起動できると確認できなかったため，両アプリを起動しなかった．The Browser CompanyはmacOS版とWindows版の停止日を2026年12月22日としている．[Arcの終了日程](https://resources.arc.net/hc/en-us/articles/44412972248471-Arc-Sunset-Key-Dates-and-What-to-Expect)

| 項目 | Arc（macOS） | Yab |
| --- | --- | --- |
| 起動条件 | 導入時のリリースノートはピン留めとFavoritesを対象とする．0.111でShiftクリックが加わり，個別に設定できる．CraはTodayタブとピン留めタブでこの操作を確認した．Craが両設定を有効にした試験では，ピン留めタブの別ホストへのリンクは `target=_blank` の有無を問わずPeekになった．同一ホストでも `_blank` はPeekになり，通常のクリックは同じタブに留まった．別ホストを開く試験用の `window.open` はPeek，⌘クリックはバックグラウンドのTodayタブになった．実験先はlocalhostと127.0.0.1であり，サブドメインや公開サフィックス，一般のスクリプトについては未確定．1.2.0で会議リンクが対象外になった．[2023年macOS版リリースノート](https://resources.arc.net/hc/en-us/articles/20498377604887-Arc-for-macOS-2023-Release-Notes) · [Craの試験記録](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#peek-and-the-copy-toasts-share-button-arc-1171-3-nov-2026-offline-arc) | Shiftクリック，Force Click，ピン留めタブで別サイトに向かう通常のクリック．⌘クリックと会議リンクは通常のタブで開く．0.39でShiftクリックをOptionクリックに替える設定が加わった．Favorites，同一サイトの判定方法，⌘以外の修飾キーの優先順は資料に記載がない．[Peekのマニュアル](https://yetanotherbrowser.com/manual/peek) · [Yab 0.39](https://yetanotherbrowser.com/changelog/0.39) |
| 寸法・配置・モーション | Craが11月3日にオフラインのArc 1.171をAccessibilityのフレームと60 fps録画で計測した．ウィンドウ1,728 × 1,084 pt，サイドバー347 ptのとき，カード幅は1,105 pt．サイドバー右側の領域の80%を占め，その中央に配置される．上下の余白は12 pt，角丸は8 pt，ナビゲーションバーは32 pt．右13 ptの位置に約34 × 33 ptのボタンが3つ並ぶ．背後のページ色の寄与は約28%．11月6日のローカルのリンク2本での計測では，カードはリンクから約205 msのease-outで拡大し，閉じると約160 msで戻った．この試験では他のウィンドウ幅を計測していない．[Craの寸法計測](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#peek-and-the-copy-toasts-share-button-arc-1171-3-nov-2026-offline-arc) · [Craのモーション計測](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#peek-grows-out-of-the-link-arc-1171-6-nov-2026-github-204-offline-arc) | マニュアルは元ページを暗くしてパネルを重ねると説明する．寸法，モーション時間，ボタン位置の記載はない．[Peekのマニュアル](https://yetanotherbrowser.com/manual/peek) |
| 閉じ方とフォーカス | Escは公式ノートに記載がある．Mac版レビューは✕，カード外クリック，⌘Wを挙げる．Craのissueは周囲のページ上で右向きに2本指でスワイプする操作と，未保存の変更がある場合の確認を報告している．AXとウィンドウの記録では，Peek内のクリック後もブラウザウィンドウがメインのままであった．11月8日にオフラインのArc 1.172.1でvisibilityとスクロールを記録した試験では，タブの切替でPeekが隠れ，戻ると同じインスタンスが再表示された．Peek内の `_blank` リンクから別タブを開いた場合も同様であった．最初のキーボードフォーカスと，閉じた際のDOMフォーカスの復元先は未計測．[2023年macOS版リリースノート](https://resources.arc.net/hc/en-us/articles/20498377604887-Arc-for-macOS-2023-Release-Notes) · [WarrenWebのレビュー](https://blog.warrenweb.net/arc-peek/) · [Cra issue #944](https://github.com/VictorKildahl/cra/issues/944) · [Craのフォーカスと表示の記録](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#peek-and-the-copy-toasts-share-button-arc-1171-3-nov-2026-offline-arc) | Esc，⌘W，暗くなったページのクリックで閉じ，元ページは元の位置に留まる．タブを切り替えると隠れ，戻ると再表示する．0.33はPeek内のスワイプによる「戻る」「進む」を記載している．閉じるスワイプ，閉じるボタンの位置，正確なキーボードフォーカスは参照資料では不明．[Peekのマニュアル](https://yetanotherbrowser.com/manual/peek) · [Yab 0.33](https://yetanotherbrowser.com/changelog/0.33) |
| 昇格と分割 | Craの11月4日のピン留めタブでの試験では，Expandまたは⌘OでTodayの先頭に昇格した．公式の1.25.1ノートはSplitボタンを記載する．Craの試験ではToday先頭に分割行ができ，左にピン留め元のコピー，右にPeekが入った．Todayタブを起点とする昇格の位置や，既存分割からの操作は未確認．[Craの昇格の記録](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#peek-and-the-copy-toasts-share-button-arc-1171-3-nov-2026-offline-arc) · [2024〜2026年macOS版リリースノート](https://resources.arc.net/hc/en-us/articles/20498293324823-Arc-for-macOS-2024-2026-Release-Notes) | ⌘Oで通常タブ，⇧⌘Oで元ページの隣に分割する．元がピン留めタブの場合，分割にはそのコピーを使う．通常タブへの昇格位置や既存分割からの操作は不明．0.47のノートはChromiumの読み込み中の昇格を記載する．[Peekのマニュアル](https://yetanotherbrowser.com/manual/peek) · [Yab 0.47](https://yetanotherbrowser.com/changelog/0.47) |
| 外部アプリ，小窓，プライベート | OSから受け取るリンクはLittle Arcの対象．1.25.1のノートによると，Peekから開くサイトにはAir Traffic Controlのルールが適用される．Craが11月3日にオフラインのArc 1.171で計測したところ，Little Arc内のShiftクリックは同じLittle Arc内で遷移した．Cra 0.1.60はCra自身のIncognitoでのPeekを記載している．ArcのIncognitoでの挙動は未確認．[2021年macOS版リリースノート](https://resources.arc.net/hc/en-us/articles/20498463803799-Arc-for-macOS-2021-Release-Notes) · [2024〜2026年macOS版リリースノート](https://resources.arc.net/hc/en-us/articles/20498293324823-Arc-for-macOS-2024-2026-Release-Notes) · [CraのLittle Arcの記録](https://github.com/VictorKildahl/cra/blob/main/docs/arc-reverse-engineering.md#little-arc-copy-url-and-shift-click-arc-1171-3-nov-2026-x-dm-offline-arc) · [Cra 0.1.60](https://crabrowser.app/release-notes/0-1-60-native-dialogs-rss-folders) | 外部アプリのリンクは設定に応じてSmall Windowかタブで開く．会議リンクはタブで開く．Small Window内とプライベートウィンドウでPeekを開けるかは不明．[Small Windowのマニュアル](https://yetanotherbrowser.com/manual/small-window) · [ウィンドウとプライベートタブ](https://yetanotherbrowser.com/manual/windows) |
| 拡張機能のツールバー操作 | Peekを開いた状態で元ページにフォーカスがあるときのArcの挙動は未計測． | — |

既存のArc/Dia調査はShiftクリックを間接資料で確認し，Peekの寸法とモーションを未確認としていた．上記のCraの計測で，特定の条件における値が得られた．Arc Help Centerの旧Peek記事は今回参照できなかった．サイドバーのエッジ表示と旧Arc Maxのホバー要約は別機能である．[Arc/Dia調査](arc-dia-components.md#2-component-inventory) · [ArcのリンクPeek紹介](https://www.youtube.com/watch?v=OOKMLMTroMo) · [Arc終了FAQ](https://resources.arc.net/hc/en-us/articles/44413577819159-Arc-Sunset-Frequently-Asked-Questions)

## Araratの現行経路とPeekの組み込み先

2026年12月5日（JST）にArarat `039ac2d9` と手元のChromium 158.0.8127.107のソースを読み取った．

| 現行経路 | Peekへの適用 |
| --- | --- |
| Blinkの `HTMLAnchorElement` は `NavigationPolicyFromEvent` を呼ぶ．macOSではShiftクリックが新規ウィンドウ，⌘クリックまたは中クリックがバックグラウンドのタブ，後者にShiftを加えるとフォアグラウンドのタブとなる．Shiftなしの⌘⌥には分割の指定があり，Option単独はダウンロードである．Chromiumのブラウザ側では `BrowserWebContentsDelegate::OpenURLFromTab` と `AddNewContents` が要求を受ける．Araratの `LinkOpeningFromGesture` は開き方だけを受ける空のコールバックである．Swiftはワークスペース起点の操作をホストに明示的に送り，エンジンのトランザクションを事後に反映する．[Chromiumの修飾キー](https://chromium.googlesource.com/chromium/src/+/refs/tags/158.0.8127.107/third_party/blink/renderer/core/loader/navigation_policy.cc) · [Chromiumのdelegate](https://chromium.googlesource.com/chromium/src/+/refs/tags/158.0.8127.107/chrome/browser/ui/browser_web_contents_delegate/browser_web_contents_delegate.cc) · [Araratのコールバック](../../engine/ararat/ararat_browser_window.cc#L425) · [Openブリッジ](../../engine/ararat/ararat_window_host.mm#L3885) · [Swiftのトランザクション処理](../../macos/Sources/AraratKit/EngineAdapter.swift#L1276) | 元ページの遷移コミットや，新規Browser・タブの通知の前に判定する．入力処理から，確認済みのリンク操作とその起点の文書を渡す．ブラウザの明示的なリンク操作からもPeekを起動できる．起点を確定できない要求はChromiumの通常の経路で開く．新規ウィンドウ指定には他の起動経路も含まれる．Swiftは起動条件に必要な状態とUIを担当する． |
| C1は選択中のタブや表示中の分割ペインのネイティブビューをホストする．C2は `NativeViewHost` にアクティブなビューを載せる．エンジンは同期時にページカードの余分な子ビューを除去する．Swiftの範囲キャプチャはページカードと同階層にオーバーレイを置く．[ページホスト](../../engine/ararat/ararat_window_host.mm#L4445) · [範囲キャプチャ](../../macos/Sources/Ararat/main.swift#L3346) · [アーキテクチャ§4.6](../architecture.md#46-windows-tabs-and-the-duties-we-take-over-from-chromes-ui) | エンジンが管理するPeekのホストを，ページビューの上とフローティングサイドバーの下に置く．C1から実装し，C2でのネイティブビューの重なり順を明示する．両方でクリッピング，ポップアップの基準座標，フォーカスを検証する．現行のC2が取り付けるビューは1つであり，分割ペインは未対応である． |
| Little WindowはポップアップBrowserである．昇格時はToday行を明示的に作り，ライブページの識別子と対応付け，既存のページを移す．移動先を検証し，失敗時は仮の行を取り消す．SwiftのコントローラとエンジンのLittle Window作成処理は，いずれもプライベートでの利用を拒む．エンジンが開いたタブをコアが取り込む処理はToday末尾に追加し，ユーザーが明示的に作るタブは先頭に追加する．[Little Windowコントローラ](../../macos/Sources/Ararat/LittleWindowController.swift#L402) · [エンジンのハンドオフとポップアップ](../../engine/ararat/ararat_window_host.mm#L3639) · [ネイティブタブの取り込み](../../core/ararat-core/src/live.rs#L950) · [タブ作成](../../core/ararat-core/src/edit.rs#L662) | 同じWebContentsを識別子ごと移す方式と，明示的にTodayへ配置する手順を使う．識別子未割当のタブがタブストリップに現れるとコアが取り込むため，昇格前のPeekはストリップの外に置く．昇格は同じホストへの挿入を必要とする． |
| 外部URLはワークスペースのルーティングを経由する．分割操作はフォーカス中のペインを指定して順序を保つ．オフレコのトランザクションは独立したメモリ上のワークスペースに送られる．[外部URLルーティング](../../macos/Sources/Ararat/main.swift#L650) · [分割操作](../../core/ararat-core/src/edit.rs#L73) · [プライベートブラウジング](../architecture.md#53-private-browsing) | OSからのリンクは既存経路で扱う．Peekは元のペインとBrowserContextを保持する．プライベートなPeekは同一のプライベートストリップとワークスペースに昇格する． |

`screen-links`は⌘クリックで開いたタブがTodayに入ることを検査し，コンテキストメニューとポップアップも扱う．引き継ぎ記録には合格の記載がある．この試験のページをPeekの検証にも使える．[アーキテクチャ§4.6](../architecture.md#46-windows-tabs-and-the-duties-we-take-over-from-chromes-ui) · [試験コード](../../macos/Sources/Ararat/main.swift#L4666) · [引き継ぎ記録](../HANDOVER.md#L79)

## Araratでの挙動

### 起動・表示・終了

Shiftクリックと自動Peekは，最上位フレームのリンクに適用する．子フレームでの操作には
Chromiumの通常の経路を使う．リンクにフォーカスしてEnterを押した場合は，
修飾キーなしのクリックと同じ自動Peekの条件を適用する．明示的な **Open Link in Peek** では，
設定を両方オフにしていても，会議リンクでもPeekを開ける．

同一タブへのリンク操作とShiftクリックのうち，設定上の対象になる操作だけが遷移前にブラウザに
問い合わせる．表示中のWebContentsにChromiumのrenderer preferencesで起動条件を渡し，
自動Peekの同一サイトの操作はrendererで除外する．問い合わせにより，ブラウザは遷移や元ページの
終了確認を始める前に，ワークスペースの現状と当初の移動先で判定できる．
対象となる `_blank` リンクはChromiumの既存の新規WebContents経路で判定する．

2026年12月6日に設計担当が会議リンクの対象を決めた．Google Meetは `meet.google.com` を対象とする．Zoomは `zoom.us` とそのサブドメインの `/j/`，`/my/`，`/wc/` を対象とする．Teamsは `teams.microsoft.com` と `teams.live.com` のmeetup-joinおよびmeetのパスを対象とする．Webexは `webex.com` のサブドメインを対象とする．

- ワークスペースのウィンドウ（プライベートを含む）では，実入力のShift＋主ボタンクリックでHTTP(S)リンクをPeekに開く．リンクのネイティブコンテキストメニューに **Open Link in Peek** を追加し，キーボードでフォーカスしたリンクからも使えるようにする．明示的なタブ・ウィンドウ・分割・ダウンロード操作と，中クリック・⌘クリック・⌘⇧クリックは既存経路を使う．Ctrlクリックはネイティブメニューを開く．フォーム送信，スクリプトによるウィンドウ生成，同一文書のフラグメント，`download` 属性付きのリンク，HTTP(S)以外も既存経路で扱う．Little Windowでは，対象となるShiftクリックはArcの実測どおり同じ窓内で遷移する．
- Little Windowのトップレベルのページで，openerを持たない `target="_blank"` のリンクを通常クリックすると，同じ窓で開く．BackとForwardでその窓の履歴を移動できる．ポップアップのように窓自身がopenerを持つ場合は，リンク先がそのopenerを操作できないよう，別のLittle Windowで開く．応答が添付ファイルの場合も，元ページが離脱の確認を求めることがある．`download` 属性，Optionクリック，メニューからのリンク保存は従来どおり扱う．Chromiumが新しい窓を許可した場合，`window.open`，`rel="opener"` の別窓リンク，`_blank` 宛てのフォーム送信，iframe内の `_blank` リンクは別のLittle Windowで開き，Chromiumが設定したopenerとフォームの送信内容を保つ．⌘クリックでは，本体をOpen inが示すSpaceに切り替え，新しいタブを選択する．本体が別のプロファイルを表示している場合も同じで，リンク元のプロファイルにSpaceがなければ，そのプロファイルの新しいLittle Windowで開く．
- ピン留めタブやFavoriteから別サイトへ向かう，修飾キーのない主ボタン操作は自動でPeekに開く．元のトップレベルページと当初の移動先を，private suffixを含むPublic Suffix Listから求めた登録可能ドメインで比較する．IPアドレス，localhost，登録可能ドメインのないホストは完全一致で判定する．スキームやポートだけが異なる場合は同じサイトとする．条件を満たす別サイトの `_blank` リンクも対象とする．同一サイトの `_blank` とスクリプトはChromiumの開き方に従う．当初の要求から開き方を決め，リダイレクトは遷移を開始した表示面で処理する．リファラ，遷移起点，リクエストの意味を保持する．判別できる会議リンクは自動PeekとShift Peekの両方の対象外とし，通常のフォアグラウンドタブで開く．設定のGeneralにLinksセクションを設け，自動PeekとShiftクリックを個別に設定できるようにする．既定では両方を有効にする．
- 1つのタブまたは分割ペインにつきPeekは1つまでとし，各ウィンドウではフォーカス中のペインのPeekだけを表示する．タブ・ペイン・Spaceを切り替えるとPeekを隠し，Chromiumにvisibilityを通知する．同じ元文書に戻ったとき，Peekが残っていれば同一ページを元のスクロール位置で表示する．Peekを維持できる範囲で復元する．元タブの別文書への遷移，削除，アーカイブ，アンロード，別ウィンドウへの移動，ウィンドウを閉じる操作で関連付けを終了する．破棄が確定してからPeekを閉じる．ウィンドウの非アクティブ化ではPeekを維持し，フォーカスは通常どおり移る．
- 分割ペインから開いたときも，ウィンドウのページカード全体を基準に配置する．幅80%を中央に置き，上下余白12 pt，角丸8 pt，ヘッダー36 ptとする．幅が狭いときは操作欄を確保するため，最大で左右計24 ptだけ残して広げる．中立の暗い色をライトでは不透明度28%，ダークでは56%で元ページに重ね，Peekには輪郭と影を付ける．ヘッダーに「戻る」「進む」，読み取り専用のアドレス，**Open as Tab**，閉じるをまとめる．Little Windowのヘッダーと同様に操作を並べると，狭い幅でも主要操作を表示できる．ネイティブのリサイズ領域とフローティングサイドバーの重なり順を維持し，リサイズ中も追従する．
- 開くときは約205 msのease-out，閉じるときは約160 msとし，座標が得られる場合はクリック位置を基準にする．キーボードから開いた場合や元の座標が無効な場合は中央でフェードする．ページは最終寸法でレイアウトし，表示レイヤーをアニメーションさせる．遷移用のページ画像は保持しない．「視差効果を減らす」設定では即時に切り替える．非表示にしたPeekは最終寸法で再表示する．スワイプでの終了と⇧⌘Tでの再表示は初回実装から外す．スワイプにはページの履歴操作との区別が必要で，再表示には明示的に閉じたWebContentsを保持する仕組みが必要になる．
- Esc，⌘W，閉じるボタン，ページ上の暗幕クリックで閉じる要求を出し，入力を消費する．サイドバーから別のタブに切り替えられる．Chromiumやネイティブのシート，メニュー，検索バー，IME変換には先に終了操作を渡す．`beforeunload` の確認ダイアログは出さずに閉じる．
- Peekを開く操作ではブラウザウィンドウをキーウィンドウに保つ．開くときに元のペインとAppKit・キーボード・アクセシビリティのフォーカスを記録する．最初の描画時には，ユーザーがすでにヘッダー内の操作に移っていない場合に限り，Peekのコンテンツにフォーカスを移す．読み込み中も「閉じる」には到達できる．TabとShift＋Tabで操作とコンテンツに移動でき，暗幕の下のページには入らない．「戻る」「進む」「再読み込み」「ページ内検索」「URLをコピー」の対象はAppKitのファーストレスポンダーで決まる．Peekのページビュー内にフォーカスがある場合に限り，これらのコマンドはPeekを対象にする．それ以外はワークスペースのページを対象にする．カードの「戻る」「進む」ボタンはPeekのページを直接操作する．閉じた時点で元の文書がアクティブなら，レンダラーと記録した対象にフォーカスを戻す．対象要素が消えた場合はページビューに戻す．ユーザーがすでに別の対象に移った場合は，そのフォーカスを保つ．ステータス表示，失敗表示，証明書の警告には既存の表示面を用いる．EscでPeekを閉じてもブラウザのフルスクリーンを維持する．Peek内のページのフルスクリーン化は昇格後に許可する．

### 昇格・履歴・プロファイル

- ChromiumがPeek内の `window.close()` を許可した場合は，カードを閉じる．最初のメインフレーム遷移がダウンロードになった場合も空のカードを閉じ，Chromiumはダウンロードを続ける．ページを表示した後に始まったダウンロードでは，カードを表示したままにする．
- **Open as Tab** または⌘Oで元のSpaceのToday先頭に挿入し，その行を選択する．ピン留めタブからのArcの実測と，Araratの明示的なタブ作成に従う．読み込み中でも，履歴スタック，スクロール，フォーム，メディア，opener関係を保持した同じWebContentsを移す．昇格時に元タブ，BrowserContext，選択世代を照合し，行とライブ識別子の関連付けを一度に確定する．古い要求や失敗時は仮の行を取り消し，元のペインが残っていればPeekを維持する．同じカードの終了と昇格は直列に処理し，後続の操作による昇格済みWebContentsの破棄と行の重複を防ぐ．元のタブ・ピン留め・既存分割は元の場所に残る．
- 分割ペインからも共有ページカードにPeekを開く．**Open as Tab**は既存の分割を維持し，Todayの新しい行を選択する．**Open in Split**は後で扱う．
- Peek内の通常リンクはPeekで遷移する．明示的な新規タブ操作は元のBrowserContextから既存経路で開く．フォアグラウンドタブを開くと元ページと一緒にPeekを隠し，バックグラウンドの場合は表示を維持する．Peekの入れ子は作らない．Chromiumのポップアップブロック，ユーザー操作，openerと拡張機能の権限判定を保つ．許可されたサイズ指定付きポップアップや認証ウィンドウは既存経路で扱い，openerを保つ．元ページを明示して呼び出した拡張機能の操作は元ページに適用する．カードの表示中にツールバーから一般の拡張機能アクションを呼び出すと，先にPeekをタブで開くよう案内を表示する．元ページにフォーカスがある場合も同様とする．コンテンツスクリプトにはプロファイルの許可を適用する．昇格を確定してから，拡張機能のタブAPIにワークスペースのタブを公開する．Peekがタブストリップの外にある間のタブイベントとactiveTab権限をChromium上で確認する．
- 通常プロファイルのPeekでは，条件を満たすコミット済みの訪問をChromiumの閲覧履歴に記録する．WebContentsは作成時にChromiumのセッションタブIDを持つ．ワークスペースへの登録，Archive，同期，セッション復元の対象になるのは昇格後である．プライベートのPeekと昇格後のタブは同じオフレコのBrowserContextを使用する．永続化される訪問履歴，Archive，ワークスペース，サムネイル，候補学習の記録は作らない．Peek内のダウンロードはChromiumのルーティングと安全確認を適用し，プライベートの場合はそのダウンロード一覧に出す．Peekを閉じた後のファイルには通常のダウンロードの扱いを適用する．
- 読み込みに失敗したPeekやクラッシュしたPeekには再試行・再読み込みを表示し，元のページを維持したまま閉じられる．

### Peek内のページからの要求

表で案内を表示するとした要求があった場合，そのPeekを閉じるか昇格するまで，カードに **Open as Tab to use this** と1行表示する．

| 要求 | 結果 | 案内 |
| --- | --- | --- |
| JavaScriptのalert，confirm，prompt | alertを閉じ，confirmは `false`，promptは `null` を返す． | 表示 |
| Peekを閉じる際やPeek内でページを移動する際の `beforeunload` | 確認ダイアログを出さずにカードを閉じるか，ページの移動を続ける． | |
| ファイル入力欄，フォルダーのアップロード | 選択を取り消す． | 表示 |
| File System Access APIのファイル選択 | Promiseを `NotAllowedError` で拒否する． | 表示 |
| カメラ，マイク，位置情報，通知などの権限 | その要求を拒否し，サイト設定を保存しない． | 表示 |
| HTTP認証 | Chromeが拡張機能に `webRequest.onAuthRequired` を通知する前に認証要求を取り消す． | 表示 |
| ページのフルスクリーン化 | 要求を拒否する． | |
| ダウンロード | 最初の遷移がダウンロードになった場合は空のPeekを閉じる．ページ表示後のダウンロードでは維持する． | |
| 印刷 | 既存の印刷プレビューを使う． | |
| `window.open`，`target=_blank`，ポップアップ | 既存のChromiumの規則に従う．フォアグラウンドタブを開いたときは元ページとともにPeekを隠す． | |
| 戻り先がないときの `history.back()` | 現在のページを維持する． | |

印刷プレビューなど，ページに付随するダイアログには，PeekのWebContents専用のモーダルホストを使う．パスワードの保存・更新の提案は，タブストリップに登録されたページが対象となる．Peek内で送信したフォームについては，ページを後からタブで開いても保存の提案は表示されない．**Open as Tab** でタブに追加した後に送信したフォームは，通常どおり提案の対象となる．Peekを開いている間も元タブは選択されたままなので，元タブのダイアログは通常どおり元タブに表示される．

## 初回リリースでの決定

| 項目 | 採用した挙動 | 見送った案 |
| --- | --- | --- |
| 起動条件 | Shiftクリックと，ピン留めタブまたはFavoriteから別サイトを開く操作を対象とする． | Shiftクリックだけでは自動で開けない．同一サイトの `_blank` やスクリプトまで含めると，openerと認証の検証が増える． |
| タブ切り替え | 元タブごとに1つ非表示にする．Peekが残っていればフォームとスクロール位置を復元する．元タブの破棄時に解放する． | 切り替え時に閉じるとフォームとスクロール位置を失う． |
| 昇格 | **Open as Tab**を提供する．同じページを元のSpaceのTodayの先頭に移す． | ピン留めタブと既存の分割に応じた配置が必要な **Open in Split** は後で扱う． |
| 履歴 | 条件を満たすコミット済みの遷移を通常の履歴に記録する．プライベートの訪問は履歴に残さない．ワークスペース，同期，Archiveの対象となるのは昇格後である． | 昇格まで履歴を遅らせると通常の閲覧履歴と訪問済みリンクの挙動が変わる． |

Todayに仮の行を作る案は昇格を単純にするが，ユーザーが保存を選ぶ前から通常タブとして公開される．独立したポップアップBrowserならLittle Windowを流用できる範囲が広いが，ウィンドウのアクティブ化や拡張機能から見えるウィンドウの扱いが加わる．iframeやURLを開き直す案では，ブラウザの遷移の意味かライブページの状態が失われる．提案では，昇格までトップレベルのWebContentsをタブストリップの外で保持する．最初の試作では，タブストリップの外にあるWebContentsにChromiumのタブヘルパーを取り付け，遷移とダイアログのコールバックを確認し，同じインスタンスを元のホストへ挿入する．通常のリンククリックを，元ページの遷移が始まる前にPeekへ切り替えられることも確認する．

## 実装時の確認

2つのローカルサイトで，同一タブ遷移，`_blank`，合成クリック，リダイレクト，会議URL，認証ポップアップ，HTTPダウンロードを試す．Escで閉じると元ページの入力欄にフォーカスが戻ることを確認する．タブを切り替えて戻り，Peek内のフォーム入力とスクロール位置を確認する．読み込み中と履歴移動後の昇格，および元ページを閉じて古くなった昇格要求を試す．ライブ識別子が1つ，Todayの先頭に行が1つであることを確認する．C1の分割とプライベートウィンドウでも試す．C2では単一ペインを検証する．C1とC2の両方で要求の表を検査し，アプリが動作し続け，カードと案内の表示が各行の結果に一致することを確認する．プライベートの分離，昇格前のセッション非復元，狭い幅，フルスクリーン，視差効果を減らす設定を確認する．[HTMLモック](peek/index.html)はピン留めした架空のページにPeekを重ねた状態で始まる．閉じると元ページが見え，Packing listへ切り替えて戻るとPeekが再表示される．出発時刻を編集してから **Open as Tab** を押すと，編集内容がTodayの先頭行に開いたページに引き継がれる．**Reset demo** で最初の状態に戻る．ネイティブのフォーカス，遷移，権限は実装時に検証する．
