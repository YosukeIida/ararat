# Yab 0.58.0とArarat Preview 0.0.2-preview.10の機能差

[英語版（正本）](yab-feature-gap.md)

YabとAraratは，Arcの作業環境を構成する基本機能を備える．Arcから移る際に目立つYabの利点は，移行対象の広さ，Chrome Web Storeからの直接インストール，Peekである．Araratは，プロファイルに保存済みのfaviconを未ロードの行にも表示できる．移行時の課題は，そのfaviconをプロファイルから参照できるようにすることである．

## 調査対象と根拠

- **Yab**の対象は `/Applications/yab.app`． `Info.plist` 上のバージョンは `0.58.0`，ビルドは `202612031628` である．**2026-12-05（JST）**に[利用規約](https://yetanotherbrowser.com/terms)（2026-09-30改定）を読み，今回の静的調査を禁止する条項がないことを確認した．作者は0.48でソースをApache-2.0で公開している．[0.42.1の調査](yab-static.ja.md)にある「クローズドソース、WebKitのみ」は当時の状況である．今回のバンドルはWebKitとリンクし，`Frameworks/YabCore.app` と `Chromium Embedded Framework.framework` を同梱する． [ソースとライセンス](https://github.com/yetanotherbrowser/yab)・[0.48](https://yetanotherbrowser.com/changelog/0.48)・[0.58](https://yetanotherbrowser.com/changelog/0.58)
- **Ararat**の対象は `/Applications/Ararat Preview.app`． `Info.plist` 上のバージョンは `0.0.2-preview.10`，ビルドは `202612041319` である．対応するタグ `v0.0.2-preview.10` と調査対象の `develop` は，いずれも `1b12e183` を指す．表ではこの時点の実装を参照する．バンドルには `Chromium Framework.framework` と `Sparkle.framework` がある．
- [先行調査の手順](yab/README.ja.md)のうち静的に実行できる手順を使った．Yab欄の**確認済み**は，公開資料で仕様を確認した機能，辞書で確認した宣言，バンドルや保存先で確認したファイルを指す．**推定**は文字列や名前から推定した動作，**未確認**は資料で判断できない動作を指す．過去の画面計測と[11月の同期調査](yab-sync.ja.md)は当時の記録として扱う．アプリ起動，REA・Ghidra，ビルド，VMの利用は省いた．Yabの利用者データはファイル配置とSQLiteスキーマだけを調べた．コード，スクリプト，素材，利用者データの複製や実際のArcデータの参照は行っていない．

## サイドバー・タブ・スペース

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| お気に入り，ピン留め，Today，入れ子フォルダ，スペース切替 | **確認済み**． `Yab.sdef` にタブの3区分とウィンドウのアクティブスペースがある．マニュアルにはフォルダの入れ子，行の移動，ピン留め欄の折りたたみがある． [スペース](https://yetanotherbrowser.com/manual/spaces)・[フォルダ](https://yetanotherbrowser.com/manual/folders) | あり． `docs/architecture.md` §§6.1, 7． | 基本の作業環境は両方にある． |
| お気に入りの共有とログイン状態 | **確認済み**．スペース単位でログイン状態を分離できる．ログイン状態を共有するスペースでは，お気に入りを共有するか個別に持つか選べる． [スペース](https://yetanotherbrowser.com/manual/spaces) | 一部あり．お気に入りはスペース単位で，プロファイルは別に選ぶ．Arcから移行したお気に入りは，プロファイルごとに最初のスペースに入る． `docs/architecture.md` §§6.1, 7． | Yabはログイン状態を共有するスペース間で，お気に入り欄も共有できる． |
| フローティングサイドバーと配置 | **確認済み**．固定，非表示，端での再表示に対応．左右のサイドバーと上部タブ列を選べる． [サイドバー](https://yetanotherbrowser.com/manual/sidebar) | 一部あり．先頭側のサイドバーを固定，非表示，フローティングにできる． `docs/architecture.md` §7． | Yabには右側配置と上部タブ列がある． |
| Todayの整理 | **確認済み**．アプリに戻ったときに自動で閉じ，取り消せる．操作中や再生中などのタブは対象外になる． [自動整理とスリープ](https://yetanotherbrowser.com/manual/tidy-and-sleep) | あり．定期的な自動アーカイブと永続的なアーカイブ一覧． `macos/Sources/AraratUI/AutoArchive.swift:20`，`docs/architecture.md` §§6.1, 7． | 両方ともTodayの蓄積を抑える．実行の契機と復元の導線は異なる． |
| 複数選択とライブフォルダ | **確認済み**．複数タブに対し一括操作できる．ライブフォルダは利用者が有効にし，PR一覧やRSSなどを追跡する． [タブ](https://yetanotherbrowser.com/manual/tabs)・[ライブフォルダ](https://yetanotherbrowser.com/manual/live-folders) | 調べたサイドバーの操作には，対応する複数選択やライブフォルダがない． `macos/Sources/AraratUI/SidebarActions.swift:74`，`docs/architecture.md` §§6.1, 7． | 一括整理と外部データ源に連動するフォルダが，それぞれ差分である． |

## Little WindowとAir Traffic Control

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 小窓，グローバルショートカット，メインウィンドウへの移動 | **確認済み**． `Yab.sdef` に `open small window` の宣言がある．マニュアルにはグローバルショートカット，メインウィンドウや別スペースへの移動，リンクのコピーがある． [Small Window](https://yetanotherbrowser.com/manual/small-window) | あり．グローバルショートカットと，プロファイルやスペースへの引き渡し． `docs/architecture.md` §7，`macos/Sources/Ararat/LittleWindowController.swift:257`，`:404`． | 基本機能は共通する．Yabは会議リンクを通常のタブで開く例外を明記する． |
| 外部リンクの振り分け | **確認済み**．サイトごとの振り分けと小窓からのルール作成．**推定**． `Settings.strings` にルール優先と直近スペースのラベルがある． [スペース](https://yetanotherbrowser.com/manual/spaces)・[Small Window](https://yetanotherbrowser.com/manual/small-window) | あり．順序付きルール，`Contains` と `Equals`，既定の行き先，プロファイルに応じた振り分け． `core/ararat-core/src/routing.rs:6`，`:39`，`:117`． | Yabは同じ移動を繰り返すとルール作成を提案する．ルールの一致条件がどこまで共通するかは未確認． |
| Peek | **確認済み**．リンクを現在のページに重ねて開き，閉じるか通常のタブに移せる． [Peek](https://yetanotherbrowser.com/manual/peek) | 文書と実装で確認したページやウィンドウの導線に，対応するオーバーレイはない．Little Windowは別のポップアップウィンドウを開く． `docs/architecture.md` §§4.6, 7． | 現在のウィンドウ内で一時的にリンク先を確認する機能がない． |

## コマンドバー

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| アドレス，検索，タブと履歴の選択，コマンド | **確認済み**．アドレス，タイトル，コマンドで検索でき，別スペースのタブも対象に含む． [The Field](https://yetanotherbrowser.com/manual/the-field) | あり．新規タブ，URL編集，検索の各モードに加え，作業環境や履歴からの候補とコマンドがある． `macos/Sources/AraratUI/CommandBarController.swift:5`，`:198`，`docs/architecture.md` §6.1． | 移動とコマンドの呼び出しを，両方とも一つの入力欄で行える． |
| 検索ショートカットと小機能 | **確認済み**．サイト内検索，定型操作，クリップボード履歴，電卓・単位換算・時刻，絵文字，状況に応じた候補． [The Field](https://yetanotherbrowser.com/manual/the-field) | 一部あり．検索エンジンの入力候補を設定できる． `docs/architecture.md` §§6.1, 7，`macos/Sources/AraratUI/SettingsGeneral.swift:57`． | Yabの入力欄は小機能の呼び出しにも使える．検索エンジンの候補は用途が異なる． |

## 分割表示

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 左右分割，境界線，フォーカス，分離 | **確認済み**．2タブの組み合わせ，幅の変更，フォーカス中のペインへのコマンド送信． [分割表示](https://yetanotherbrowser.com/manual/split-view) | あり．分割行を持ち，フォーカス中のペインを操作できる．ペインの追加，移動，分離，向きの変更に対応する． `macos/Sources/AraratUI/PaneCommands.swift:6`，`core/ararat-core/src/edit.rs:56`． | 2ペインの基本操作は共通する．Araratは上下分割と3ペイン以上にも対応する． |
| 分割の保存 | **確認済み**．Pin Pairはペアと幅をお気に入りタイルに保存する．Arcから左右分割を引き継げる． [0.35](https://yetanotherbrowser.com/changelog/0.35)・[移行](https://yetanotherbrowser.com/manual/bring-in) | 一部あり．ピン留めされた分割行と複数ペインのレイアウト復元． `docs/architecture.md` §§4.6, 5.2，`macos/Sources/AraratUI/SidebarView.swift:4209`． | 分割はピン留め行でも保存できる．Yabにはペアを正方形のタイルにする機能がある． |

## 履歴・favicon・Arcからの移行

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 履歴とブックマーク | **確認済み**．履歴をタイトル，URL，ページ本文で検索できる．ブックマーク，フォルダ，ブックマークバーがある． [履歴](https://yetanotherbrowser.com/manual/history)・[ブックマーク](https://yetanotherbrowser.com/manual/bookmarks-and-downloads)・[外観](https://yetanotherbrowser.com/manual/appearance) | 一部あり．コマンドバーはChromiumの履歴を検索する．Chromiumがブックマークを管理し，Libraryにはアーカイブとダウンロードがある． `docs/architecture.md` §§5.1, 6.1, 7． | Yabには本文を対象にした履歴検索と専用のブックマークUIがある． |
| 保存済みのページアイコン | **確認済み**．リリースノートに，サイトやページ別のアイコンを再起動やスリープ後も保持するとある．**推定**．下記のクエリとPNGの配置は移行時にアイコンを再利用する手掛かりである． [0.47](https://yetanotherbrowser.com/changelog/0.47)・[0.55](https://yetanotherbrowser.com/changelog/0.55) | 対象のAraratプロファイルに該当URLの対応付けがあれば表示できる． `macos/Sources/Ararat/SidebarFaviconCache.swift:31`，`engine/ararat/ararat_window_host.mm:4728`． | 新規のAraratプロファイルへのArc移行には，faviconの取り込みがない．詳細は下記． |
| Arcの作業環境 | **確認済み**．スペース，お気に入り，ピン留め，入れ子フォルダ，外観，分割ペアを取り込み，必要になってからページをロードする． [移行](https://yetanotherbrowser.com/manual/bring-in) | あり．サイドバーとウィンドウの状態，外観，対応するAir Traffic Controlルール，プロファイル名．ショートカットのファイルは読むが，対応していない上書き設定はスキップ件数を報告する． `macos/Sources/AraratUI/ArcImportFiles.swift:40`，`core/ararat-core/src/import.rs:168`，`:247`，`docs/architecture.md` §§5.2, 7, 9． | 両方とも作業環境を引き継げる．Araratは対応するArcの振り分けルールを取り込む． |
| 作業環境以外のArcデータ | **確認済み**．マニュアルは履歴，ブックマーク，パスワード，カード，ログイン状態，Web Storeからの有効な拡張機能の再インストールを挙げる．0.36でArc Boostの移行が告知された． [移行](https://yetanotherbrowser.com/manual/bring-in)・[0.36](https://yetanotherbrowser.com/changelog/0.36) | 製品版のArc移行UIにはない．エンジンのパスワード取り込みにはフィクスチャでの検証経路がある． `macos/Sources/AraratUI/OnboardingModel.swift:229`，`engine/ararat/ararat_passwords.mm:552`，`docs/architecture.md` §9． | Yabは移行直後に必要な利用者データを，より広く引き継ぐ． |
| 他ブラウザからの移行 | **確認済み**．複数のChromium系ブラウザ，Safari，Firefox，Zenに対応する．移行できるデータは元のブラウザによる． [移行](https://yetanotherbrowser.com/manual/bring-in) | この版の製品UIで接続されている移行元はArc． `macos/Sources/Ararat/ArcImport.swift:13`，`:28`． | AraratはArc以外からの移行経路が限られる． |

### Araratで一度も開いていない行のfavicon

- **Yabのクエリはバイナリ内の文字列として確認済み**． `Contents/MacOS/yab` のクエリは，`icon_mapping` と `favicon_bitmaps` を `icon_id` で結合する． `page_url` の完全一致と幅16～256ピクセル（両端を含む）で絞り，最も幅の大きい画像1件を選ぶ．結合キーは `icon_id`，URLは絞り込み条件である．寸法の条件は幅だけにかかる．Yab自身の `Chromium/` 配下の `Favicons` を書き込み不可で開き，読み取ったスキーマでもテーブル名と列名を確認した．
- **Yabの保存配置は確認済み**．YabのApplication Support配下の `icons/` と `icons/pages/` の両方にPNGがある．前者にはホスト名に見える名前とそれ以外の名前があり，後者には16進文字列の名前がある．ホスト単位で保存し，ページ単位では識別子をハッシュ化するという解釈は**推定**である．ハッシュの入力，検索順，代替アイコンの探索順は未確認．
- **Yabの移行時の動作は推定**．アプリの移行説明に，ピン留めタブやスペースにアイコンを伴わせる旨がある．この文字列，SQL，保存アイコンに関するリリースノートから，faviconの再利用が示唆される．Arcからの移行で開く元データベース，各キャッシュに画像を登録する時点，一度も開いていない移行行すべてへの表示は未確認である．スキーマを調べたファイルはYabのサポートディレクトリにあった．データベースのレコードは読み取っていない．
- **Araratの検索経路はソースで確認済み**．サイドバーは表示中のスペースのプロファイルを使い，画面に出る未ロード行のURLを問い合わせる．ロード済みのタブから画像を得られる場合はそれを使う．コマンドバーには別のプロファイル別キャッシュがある．ホストは対象の通常プロファイルを取得し，プライベートウィンドウやoff-the-recordプロファイルを除外して，ページの `GURL` を `FaviconService::GetRawFaviconForPageURL` に渡す．`fallback_to_host=true` のため，HTTP または HTTPS のページにアイコンの対応付けがないときは，同じホスト名の別のページに保存されたアイコンが使われることがある．そのため，一度も開いていないタブの行にもアイコンが表示されることがある．この検索ではネットワーク通信を行わない． `macos/Sources/Ararat/main.swift:3557`，`macos/Sources/Ararat/SidebarFaviconCache.swift:42`，`:97`，`engine/ararat/ararat_window_host.mm:5930`．
- **Araratの移行経路はソースで確認済み**．製品UIはサイドバーのJSONを読み，利用できる場合はウィンドウ，ショートカット，振り分け，プロファイル名のJSONも読み，作業環境のデータをストアに渡す．faviconデータベースや画像は渡さない．対象プロファイルに対応付けがない行は，その後の閲覧で同じプロファイルに当該URLの対応付けが保存されれば，アイコンを表示できる．アーキテクチャ§§9，14の製品経路の説明では「4ファイル」としている．§7の記載どおり，実装はArcの `User Data/Local State` を含む5ファイルを対象とする． `macos/Sources/AraratUI/ArcImportFiles.swift:21`，`:40`，`macos/Sources/AraratUI/OnboardingModel.swift:229`．

## ダウンロード

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 一覧，状態，保存先 | **確認済み**．ダウンロード履歴と完了表示のあるツールバー項目．**推定**． `Settings.strings` に保存先選択のラベルがある． [ブックマークとダウンロード](https://yetanotherbrowser.com/manual/bookmarks-and-downloads)・[0.46](https://yetanotherbrowser.com/changelog/0.46) | あり．ポップオーバー，検索可能なLibraryページ，保存フォルダ，ファイルごとに保存先を指定する設定． `macos/Sources/AraratUI/DownloadsPopover.swift:207`，`macos/Sources/AraratUI/DownloadsPageView.swift:135`，`macos/Sources/AraratUI/SettingsGeneral.swift:77`． | 通常のダウンロード操作は共通する． |
| ファイル名の提案とファイル検索 | **告知を確認済み**．Tidy downloadsによるファイル名の提案．Filesは対応するファイルの本文も検索し，メール添付も対象にする． [0.36](https://yetanotherbrowser.com/changelog/0.36)・[0.35](https://yetanotherbrowser.com/changelog/0.35) | ダウンロード検索はある． `macos/Sources/AraratUI/DownloadsPageView.swift:135`． | Yabのファイル検索は対象が広く，改名支援もある． |

## プライバシーとセキュリティ

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| プライベートブラウジングとデータ消去 | **確認済み**． `Yab.sdef` の列挙対象にプライベートタブは含まれない．プライバシー設定には複数種類のデータを消去する機能がある． [プライバシー](https://yetanotherbrowser.com/manual/privacy) | あり．インメモリの専用作業環境，off-the-recordコンテキスト，閲覧データの消去と保持期間設定． `docs/architecture.md` §§5.3, 7，`macos/Sources/AraratUI/SettingsPrivacy.swift:13`． | Yabはプライベートタブの操作を文書化する．Araratは専用ウィンドウを使う． |
| 広告，トラッカー，プライバシーシグナル | **確認済み**．リスト方式の内蔵ブロッカーとサイト単位の例外．利用統計とクラッシュレポートの設定もある．GPCとCookie設定の同等性は**未確認**． [広告ブロッカー](https://yetanotherbrowser.com/manual/ad-blocker)・[プライバシー](https://yetanotherbrowser.com/manual/privacy) | サードパーティCookieとGPCの設定がある．内蔵ブロッカーを持たないことは決定済み．Safe Browsingの設定は未決定． `macos/Sources/AraratUI/SettingsPrivacy.swift:22`，`docs/architecture.md` §§9, 14． | 内蔵ブロッカーの有無は製品方針の違いである．設定項目だけでは安全性の同等性は判断できない． |
| パスワード，パスキー，自動入力 | **確認済み**．Keychainに保存するパスワード，ワンタイムコード，カードと住所の自動入力．Chromiumでのパスキー自動入力はリリースノートに記載がある． [パスワード](https://yetanotherbrowser.com/manual/passwords)・[カードと住所](https://yetanotherbrowser.com/manual/cards-and-addresses)・[0.47](https://yetanotherbrowser.com/changelog/0.47) | Chromiumのパスワード保存と自動入力．パスワード管理とデバイス認証のUIがある．WebAuthnの取得・作成ダイアログは§15に検証の記述がある． `macos/Sources/AraratUI/SettingsPasswords.swift:102`，`docs/architecture.md` §§4.4, 15． | YabにはTOTP管理と，対象範囲の広い自動入力UIがある．両エンジンにおけるパスキーの挙動は未確認． |

## 拡張機能

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 実行環境と管理 | **確認済み**．WebKitではブラウザ側が一部のAPIを補い，ChromiumタブではChrome拡張機能の実行環境を使う．ピン留め，ポップアップ，サイドパネル，サイト権限を文書化している． [拡張機能](https://yetanotherbrowser.com/manual/extensions)・[0.46](https://yetanotherbrowser.com/changelog/0.46) | Chromiumで対応．プロファイル単位の一覧と権限，アクションポップアップ，エンジンのAPI． `macos/Sources/AraratUI/SettingsPane.swift:83`，`engine/ararat/ararat_extensions.mm:642`，`docs/architecture.md` §9． | Araratは一つのエンジンを使う．Yabは互換性が異なる二つのエンジンから，同じ拡張機能の一覧を利用できる． |
| インストールと移行 | **確認済み**．Chrome Web Storeからの直接インストール，URL・IDによる追加，展開済み拡張機能の読み込み，移行時の再インストール． [拡張機能](https://yetanotherbrowser.com/manual/extensions) | 一部あり．既存の拡張機能を管理できる．製品UIにはWeb Storeからの追加とArcからの移行がない．展開済みフィクスチャの読み込みは検証専用． `engine/ararat/ararat_extensions.mm:504`，`docs/architecture.md` §9． | 利用者が検証付きでWeb Storeからインストールできる経路が主な差分である．移行時の再インストールにも使える． |
| ユーザースクリプト，Boost，プラグインストア | **確認済み**．サイト単位のカスタマイズ，Boostとプラグインのストア，ユーザースクリプト管理拡張機能への対応が文書化されている． [Boostとストア](https://yetanotherbrowser.com/manual/store)・[0.47](https://yetanotherbrowser.com/changelog/0.47) | 調査範囲にArarat専用の同等機能はない． `docs/architecture.md` §9． | Yabにはカスタマイズやプラグインを扱う専用の機能がある． |

## 設定

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 設定の検索，Look，ショートカット，更新 | **確認済み**．設定の検索，スペース別のLook，キーの変更，StableとNightlyの更新． [設定](https://yetanotherbrowser.com/manual/settings)・[外観](https://yetanotherbrowser.com/manual/appearance)・[更新](https://yetanotherbrowser.com/manual/updates-and-feedback) | あり．検索可能な設定，Lookエディタ，ショートカットの記録，Sparkle． `docs/architecture.md` §§7, 12，`macos/Sources/Ararat/AppUpdates.swift:106`． | 基本機能は共通する．配布チャネルや更新時のUIは異なる． |
| 配置，ページの既定値，プロファイル | **確認済み**．密度，左右サイドバー，上部タブ，フォント，タブアイコンの選択． [外観](https://yetanotherbrowser.com/manual/appearance) | 一部あり．Look，Websites，Profilesがある．プロファイルごとに既定の検索エンジンを設定できる． `macos/Sources/AraratUI/SettingsPane.swift:52`，`:63`，`macos/Sources/AraratUI/SettingsProfiles.swift:118`． | YabにはブラウザUIの配置の選択肢が多い．Araratは複数スペースから利用できるプロファイルを設定できる． |
| ページエンジンの選択 | **確認済み**．Apple siliconでは新しいタブやサイトごとにエンジンを選べる．バンドルにもChromium Frameworkがある． [0.46](https://yetanotherbrowser.com/changelog/0.46)・[0.56](https://yetanotherbrowser.com/changelog/0.56) | macOS PreviewはChromiumを使う． `docs/architecture.md` §§4.2, 9． | サイト単位のエンジン選択はアーキテクチャに関わる差分である． |

## 同期

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| 作業環境の暗号化同期と端末の追加 | **確認済み**．MacとiPhoneのオプトイン同期．同じApple IDでの端末検出，コードまたは復旧キーでの端末追加．Yabのデータフォルダに `sync.sqlite` がある． [同期マニュアル](https://yetanotherbrowser.com/manual/sync)・[11月の調査](yab-sync.ja.md) | 計画あり．設定のSyncに対応するページは未実装． `macos/Sources/AraratUI/SettingsPane.swift:85`，`docs/architecture.md` §8． | Yabはサービスとクライアントを提供している．Araratのプロトコルとサーバーは設計段階である． |
| 同期対象とモバイル版 | **確認済み**．作業環境，ブックマーク，設定，アイコン，最近の履歴，パスワード，ストア拡張機能，一部のAIデータ．公式サイトにiPhoneベータとAndroidアルファへのリンクがある． [同期マニュアル](https://yetanotherbrowser.com/manual/sync)・[公式サイト](https://yetanotherbrowser.com/) | 作業環境，設定，リンク振り分け，ショートカット，パスワード，拡張機能を計画．履歴は後の段階で，iPhone版も計画段階． `docs/architecture.md` §§8.4, 10． | Yabは同期対象が広く，モバイルクライアントを試用できる． |

## AI機能

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| ページへの質問，選択範囲の処理，タブ上のエージェント | **確認済み**． `Yab.sdef` に `ask` の宣言がある．マニュアルには接続可能なモデル，選択範囲の処理，エージェント用タブ，影響のある操作の確認がある． [エージェント接続](https://yetanotherbrowser.com/manual/connect-agents)・[選択範囲の処理](https://yetanotherbrowser.com/manual/selection-commands)・[権限](https://yetanotherbrowser.com/manual/permissions) | この版のコマンドやロードマップに同等の機能はない． `docs/architecture.md` §§6.1, 15． | Yabにはブラウザ内のアシスタントを使う一連の操作がある． |
| メモリ，スキル，定期実行，外部連携 | **確認済み**．利用者が読めるメモリ，サイト別スキル，スケジュール実行，外部エージェントとのインターフェース． `Yab.sdef` には `show mail` の宣言もある． [スキル](https://yetanotherbrowser.com/manual/skills)・[定期実行](https://yetanotherbrowser.com/manual/routines)・[MCP](https://yetanotherbrowser.com/manual/mcp) | 調査したコアとロードマップには同等の機能はない． `docs/architecture.md` §§6.1, 15． | 独自の権限管理と実行状態の管理を要する製品機能である． |

## 体感性能に関わる挙動

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| セッションの遅延復元 | **確認済み**．復元や移行で作られたタブは，選択されるまでスリープ状態にできる． [公式README](https://github.com/yetanotherbrowser/yab)・[移行](https://yetanotherbrowser.com/manual/bring-in) | あり．選択された行と表示中の分割メンバーを復元し，ほかの行は未ロードのまま保持する． `docs/architecture.md` §5.2． | 両方とも起動時にすべてのページをロードせずに済む． |
| メモリ圧迫時のスリープ | **確認済み**．メモリ圧迫時にアイドルページを解放する．サイト別の除外，再生中・通話中・入力中などの例外，手動スリープがある． [自動整理とスリープ](https://yetanotherbrowser.com/manual/tidy-and-sleep) | 同等の利用者設定は確認できなかった．未ロード行と自動アーカイブはある． `docs/architecture.md` §§5.2, 6.1． | Yabではサイドバーの行を保持したまま，アイドルページのメモリを解放できる． |
| リサイズ・切替時の表示 | **文書で確認済み**．リリースノートにはリサイズの改善と，再読み込みやスリープ復帰時のアイコン維持がある．過去の実測は0.42.1を対象としている． [0.35](https://yetanotherbrowser.com/changelog/0.35)・[0.55](https://yetanotherbrowser.com/changelog/0.55)・[先行計測](yab-observed.ja.md) | サイドバーページの事前レイアウト，遅延復元，切替UIのサムネイルとfaviconへのフォールバックがある． `docs/architecture.md` §7，`macos/Sources/AraratUI/TabSwitcher.swift:154`． | 今回のインストール済みバージョン同士の速度やメモリ使用量は未計測． |

## その他の機能

| 機能 | Yab 0.58.0 | Ararat Preview | 差分 |
| --- | --- | --- | --- |
| リーダーモード，翻訳，ページのカスタマイズ | **確認済み**．リーダーモード，オンデバイス翻訳，要素の非表示，サイトの外観変更． [リーダーモード](https://yetanotherbrowser.com/manual/reading-mode)・[翻訳](https://yetanotherbrowser.com/manual/translate)・[Boostとストア](https://yetanotherbrowser.com/manual/store) | 同等の製品機能は確認できなかった．ページ翻訳は未決定． `docs/architecture.md` §§9, 14． | リーダーモードと翻訳は，それぞれ単独で追加できる機能である． |
| フローティング動画，保護された動画，通話 | **確認済み**．フローティング動画，ミニプレーヤー，会議用UI，保護された動画のWebKitでの再生． [フローティング動画](https://yetanotherbrowser.com/manual/floating-video)・[通話](https://yetanotherbrowser.com/manual/calls-and-meetings)・[0.46](https://yetanotherbrowser.com/changelog/0.46) | 専用の通話UIとフローティングプレーヤーは確認できなかった．DRMは未決定． `docs/architecture.md` §§4.6, 9, 14． | 専用のメディア操作と二つのエンジンによるDRM対応は別の差分である．Chromiumに内蔵する各メディア機能の挙動は未検証． |
| キャプチャ，ページのコピー，PDF | **確認済み**．ページ全体や範囲を指定したキャプチャ，ページのMarkdownコピー．0.35でPDFの記入・署名が告知された． [キャプチャ](https://yetanotherbrowser.com/manual/capture)・[コピー](https://yetanotherbrowser.com/manual/copying)・[0.35](https://yetanotherbrowser.com/changelog/0.35) | 一部あり．Site Controlsでページ全体や範囲を撮影できる． `macos/Sources/AraratUI/SiteControlsPopover.swift:344`，`macos/Sources/Ararat/main.swift:3293`． | キャプチャは両方にある．Yabには枠付きのキャプチャ，Markdownコピー，PDFへの署名がある．これらに対応するArarat独自の機能は確認できなかった． |
| 開発者ツールとスクリプト操作 | **確認済み**．ローカルサイト用のDeveloper Mode，エンジン別のWebKitインスペクタまたはChrome DevTools，`Yab.sdef` のAppleScriptインターフェース． [Developer Mode](https://yetanotherbrowser.com/manual/developer-mode)・[0.46](https://yetanotherbrowser.com/changelog/0.46) | 一部あり．ChromiumのDevToolsをアプリ内で使える．インストール済みバンドルにスクリプト用辞書は見つからなかった． `docs/architecture.md` §§4.6, 15． | Yabにはローカルサイト用UIと，タブやスペースをスクリプトで操作するインターフェースがある． |
| メール，購入履歴，カレンダー | **確認済み**．Gmailの統合，メールの振り分け，カレンダー機能．0.35で購入や契約更新の一覧が告知された． [メール](https://yetanotherbrowser.com/manual/mail)・[0.35](https://yetanotherbrowser.com/changelog/0.35) | Webページの閲覧は可能．調査範囲に専用のメールクライアントや購入一覧はない． `docs/architecture.md` §§1, 7, 15． | Arcのブラウザ操作とは別の製品領域である． |

## Araratで実装する価値がある差分の順位

1. **Arcから取り込んだ未ロード行のfaviconを移行する．** 初回起動時に，移行した行を見分けやすくなる．Araratには，表示中の未ロード行をプロファイル単位で非同期に参照する経路がある．移行でもこの経路を使い，後の閲覧で得たアイコンを優先できる．同一ホストでURLが異なる場合やアイコンが欠けている場合を含め，URLとプロファイルの分離をフィクスチャで検証する．
2. **Chrome Web Storeからの直接インストールを実装する．** 通常のインストールと権限確認を提供すれば，パスワード管理や広告ブロックなどに必要な拡張機能を利用者が導入できる．Arcから一覧を読み取り再インストールする際にも同じ経路が使える．導入済み拡張機能の管理UIはすでにある．
3. **Arcの履歴と保存済みパスワードを，利用者が選択した場合に移行する．** 初日からコマンドバーで過去のページを見つけられ，ログイン情報を再入力する手間を減らせる．パスワードにはエンジン側のフィクスチャ検証がある．Cookieやセッションの移行は，扱う認証情報の性質が異なるため別の判断とする．
4. **Peekを追加する．** Arcで日常的に使う操作であり，実装済みのLittle Windowを補う．元のタブとフォーカスを保持し，プレビューから通常のタブへ移すときの挙動を先に決める．
5. **作業環境のオプトイン同期を追加する．** 複数台で使い始めた利用者がスペースやタブを引き継げる．まず作業環境のレコードを対象とし，§8の認証と失効の要件に従う．
6. **ページをスリープさせる方針の前に，メモリ圧迫時の挙動を計測する．** 差分はロード済みのバックグラウンドページにある．再生，フォーム入力，分割表示を含む実際の作業条件で，メモリ削減量と復帰コストを比較する．

## Yabの公開仕様を上回るAraratの機能

静的な根拠で確認できるのは，Araratの実装と，公開されたYabの仕様の範囲である．Yabに未文書化の同等機能があるかは未確認である．

- **上下分割と3ペイン以上の分割．** Araratは分割の向きを変更し，既存の分割にペインを追加できる．Yabの分割表示マニュアルは左右2ペインを記述する． `core/ararat-core/src/edit.rs:56`，`:71`． [Yabの分割表示](https://yetanotherbrowser.com/manual/split-view)
- **作業環境専用の検索可能なアーカイブ．** AraratのLibraryは，アーカイブ行を保持し，グループ化された行も含めて検索，復元，削除に対応する．Yabの公開資料には自動クローズと取り消し，最近閉じたタブ，履歴の閲覧がある． `macos/Sources/AraratUI/LibraryView.swift:90`，`docs/architecture.md` §7． [Yabのタブ自動整理](https://yetanotherbrowser.com/manual/tidy-and-sleep)・[Yabの履歴](https://yetanotherbrowser.com/manual/history)
- **ArcのAir Traffic Controlルールの取り込み．** Araratは対応するルールを取り込み，条件の一致方法や行き先を設定できる．Yabはサイトごとの振り分けを文書化している．移行マニュアルに振り分けルールの取り込みの記載はない． `core/ararat-core/src/import.rs:175`，`core/ararat-core/src/routing.rs:6`，`:39`． [Yabの移行](https://yetanotherbrowser.com/manual/bring-in)・[Yabのスペース](https://yetanotherbrowser.com/manual/spaces)
- **GPCと履歴保持期間の明示的な設定．** AraratのPrivacyに両方の項目がある．調べたYabのマニュアルには別の設定項目が記載されている． `macos/Sources/AraratUI/SettingsPrivacy.swift:37`，`:48`． [Yabのプライバシー](https://yetanotherbrowser.com/manual/privacy)
