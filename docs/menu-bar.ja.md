# macOSのメニューバーと各項目の行き先

Araratの開発者がChromiumの更新時に，メニューの項目と行き先を照合するための一覧である．Chromium 159.0.8154.113の `chrome/browser/ui/cocoa/main_menu_builder.mm` に [menu-bar.patch](../engine/patches/ararat/menu-bar.patch) を適用した定義と，[Runtime.installCoreMenu](../macos/Sources/Ararat/main.swift)，[AppUpdates.install](../macos/Sources/Ararat/AppUpdates.swift) を対象とした．

## Chromiumの画面に対応する項目

| メニュー項目 | Chromiumの機能 | Araratで開く画面 |
| --- | --- | --- |
| Ararat › About Ararat（40018） | `chrome://settings/help` | Settings › About．AraratとChromiumの版を表示し，Sparkleで更新を確認する |
| Ararat › Settings…（40015） | 設定 | 表示中のSpaceの設定．SpaceがなければSettings › Spaces |
| Ararat › Delete Browsing Data…（40013） | 閲覧データの削除 | Settings › Privacy › Clear browsing data．シートで対象のプロファイルを確認してから削除する |
| Window › Downloads（40012） | `chrome://downloads/` | Library › Downloads．プライベートウィンドウではそのウィンドウのダウンロード一覧を開く．一覧が空のときは無効 |
| Window › Extensions（40022） | `chrome://extensions/` | Settings › Extensions |
| Help › Ararat Help（40020） | 製品ヘルプ | [AraratのREADME](https://github.com/YosukeIida/ararat#readme)（従来どおり） |
| File › Print… | 印刷プレビュー | 専用画面なし．Chromiumの印刷処理を維持 |
| View › Cast… | キャスト先の選択 | 専用画面なし．Chromiumの処理を維持 |
| View › Developer › View Source，Developer Tools，Inspect Elements，JavaScript Console | ソース表示，開発者ツール | 専用画面なし．Chromiumの処理を維持 |
| Window › Name Window…，Task Manager | ウィンドウ名の設定，タスク管理 | 専用画面なし．Chromiumの処理を維持 |
| History | 履歴一覧 | メニューなし．コマンドバーの履歴検索は一覧とは機能が異なる |
| Bookmarks | ブックマーク管理 | メニューなし．ピンとお気に入りはSpace内の項目 |
| Profiles | プロファイル管理 | メニューなし．Settings › Profilesあり |
| Passwords | パスワード管理 | メニューなし．Settings › Passwordsあり |

About Araratはブラウザウィンドウがなくても開く．プライベートウィンドウからは通常のSettingsを開き，既に開いていれば同じウィンドウでAboutに移動する．

アドレスで直接開くページの変更は `chrome://settings/help` に限る．[About専用のCSS](../engine/patches/ararat/about-page.patch) でChromiumの更新状態，更新用ボタン，ヘルプリンクを非表示にした．エンジンの版とライセンスを残し，他の設定ページやタブの作成処理に影響させないためである．Chromium内部の更新状態の取得処理は変わらない．

## 全項目

英語表示を基準とし，区切り線と同じ操作の別ショートカットを省略した．Services，共有先，ウィンドウ一覧など，macOSや利用環境によって変わる項目は種類を示す．

| メニュー | 項目（表示順） |
| --- | --- |
| Ararat | About Ararat，Check for Updates…，Settings…，Delete Browsing Data…，Services，Hide Ararat，Hide Others，Show All，Quit Ararat |
| File | New Tab，New Window，New Incognito Window，New Little Window，Reopen Closed Tab，Open Location…，Open File…，Close Tab，Close Window，Share，Save Page As…，Print… |
| Edit | Undo，Undo Clear Tabs／Undo Archive Tabs，Redo，Cut，Copy，Paste，Paste and Match Style，Delete，Select All，Find，Spelling and Grammar，Substitutions，Transformations，Speech，Copy Link．AppKitがStart Dictation…，Emoji & Symbolsなどを追加する |
| Edit › Find | Search the Web…，Find…，Find Next，Find Previous，Use Selection for Find，Jump to Selection |
| Edit › Spelling and Grammar | Show Spelling and Grammar，Check Document Now，Check Spelling While Typing，Check Grammar With Spelling |
| Edit › Substitutions | Show Substitutions，Smart Quotes，Smart Dashes，Text Replacement |
| Edit › Transformations | Make Uppercase，Make Lowercase，Capitalize |
| Edit › Speech | Start Speaking，Stop Speaking |
| View | Toggle Sidebar，Toggle Library，Reset Sidebar Width，Back，Forward，Stop，Reload This Page，Force Reload This Page，Clear Cache，Clear Cookies，Enter／Exit Full Screen，Actual Size，Zoom In，Zoom Out，Cast…，Developer |
| View › Developer | View Source，Developer Tools，Inspect Elements，JavaScript Console，Allow JavaScript from Apple Events |
| Spaces | New Space…，Rename Space，Next Space，Previous Space，各Space名，Space Settings…，Manage Spaces… |
| Tabs | Next Recent Tab，Previous Recent Tab，Pin Tab，Duplicate，Mute Site，Move to Space（1〜9），Move Tab to New Window，Add Split View，Focus Next Pane，Focus Previous Pane，New Folder，Rename，Delete Folder |
| Archive | Show Library，Clear Archive… |
| Window | Minimize，Zoom，Show As Tab，Name Window…，Downloads，Extensions，Task Manager，Bring All to Front，各ウィンドウ名 |
| Help | メニュー検索，Ararat Help |

## 回帰試験

`menuPagesUseAraratDestinations` は各項目の接続先とLibraryの切り替えを検査する．`--ararat-check=empty` では，従来Chromiumのタブを期待していた3項目とAboutを実際のメニューから実行し，タブが増えずに該当画面に移動することを確認する．プライベートウィンドウからのAboutとSettingsの再利用も検査する．最後のウィンドウを閉じた場合は `--ararat-check=close`，Aboutのウィンドウ表示とエンジンの版は `--ararat-screen=settings-about` で確認する．
