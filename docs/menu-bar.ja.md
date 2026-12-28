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

## タブがないときの予約ショートカット（TASK-277 #2）

Chromium 159.0.8154.113とArarat `c4becb966` のソースを照合した．窓を作らない静的試験で，メニューから実行できるのに予約キーだけが空のBrowserで消費される項目は，`c3ab49e9` の直前ではQuit Araratだけ，修正後は0件だった．

1. Chromiumの `chrome/browser/ui/accelerator_table.cc` の `kReservedCommandIds` 12件と，パッチ適用後の `cocoa/main_menu_builder.mm` の項目を照合した．`global_keyboard_shortcuts_mac.mm` の `MenuCommandForKeyEvent` が変換する `performClose:` と `terminate:` を含めて7件が残る．New Isolated WindowとCycleの2件はメニューから除外され，Select Next／Previous Tabはメニュー外のキーである．
2. [main.swift](../macos/Sources/Ararat/main.swift) の `installCoreMenu` がNew WindowとReopen Closed Tabのアクションを差し替える．[ararat_window_host.mm](../engine/ararat/ararat_window_host.mm) の `ExecuteCommand` がChromiumより先に `dispatchWorkspaceCommand:keyEvent:` を呼び，New Tab，Close Tab，通常窓のClose Windowを処理する．
3. 残るNew Incognito WindowとQuit Araratを[空のBrowserで実行するコマンド](../engine/patches/ararat/empty-browser-menu-commands.patch)と照合した．修正前は `IDC_EXIT` が欠けていた．Browserの作成前は `WillExecuteCommand` がこの2件を先取りしない．予約されないメニュー項目は `ChromeCommandDispatcherDelegate.postPerformKeyEquivalent` がメニューに渡す．

表は左から，空のSpaceを前面にした通常窓（別プロファイルを含む），空の通常窓だけ，新規プライベート窓，Little Windowだけ，Settingsだけの順．○は有効なときにメニューと同じ処理に届く，×はキーだけが効かない，－は対象がなく無効が正しい，△は対象やフォーカスがあれば○，なければ－を表す．キー未設定の項目はメニューの行き先で分類した．実機での有効表示や個別のキー割り当ての競合は未検証である．

| メニュー項目（同じ判定をまとめた） | Space | 通常 | 私用 | Little | Settings | 根拠 |
| --- | --- | --- | --- | --- | --- | --- |
| Araratの全項目，Helpの全項目 | ○ | ○ | ○ | ○ | ○ | 上記3，installCoreMenu，AppUpdates.install，AppKit |
| File › New Window，New Incognito Window，Close Window | ○ | ○ | ○ | ○ | ○ | 上記2，3，newRegularWindow，performClose: |
| File › New Tab，Open Location… | ○ | ○ | ○ | △ | △ | dispatchWorkspaceCommand，ValidateUserInterfaceItem（popupのLocationは無効） |
| File › New Little Window | ○ | ○ | △ | － | － | newLittleWindowが通常窓を選ぶ |
| File › Reopen Closed Tab，Archive › Clear Archive… | △ | △ | － | － | － | archiveActionsEnabled |
| File › Open File… | ○ | ○ | ○ | △ | △ | IDC_OPEN_FILE，ValidateEmptyCommand |
| File › Close Tab，Share，Save Page As…，Print… | － | － | △ | △ | － | performWorkspaceCommand，ChromiumのIsCommandEnabled |
| Edit › Undo Clear Tabs／Undo Archive Tabs | △ | △ | － | － | － | clearUndoMenuEnabled |
| Edit › Copy Link | － | － | △ | － | － | copySelectedLinkForCommand |
| Editのその他全項目（Find，Spelling and Grammar，Substitutions，Transformations，Speechの全項目を含む） | △ | △ | △ | △ | △ | AppKitのfirst responder，dispatchPageCommand |
| View › Toggle Sidebar，Reset Sidebar Width | ○ | ○ | ○ | － | － | workspaceMenuTarget，privateWorkspaceCommands |
| View › Toggle Library，Archive › Show Library | ○ | ○ | － | － | － | privateWorkspaceCommands，toggleLibrary |
| View › Enter／Exit Full Screen | ○ | ○ | ○ | △ | △ | toggleFullScreen: |
| View › Clear Cache，Clear Cookies | － | － | △ | － | － | validateMenuItemのcurrentSiteDomain |
| Viewの残りのページ操作，Developerのページ操作 | － | － | △ | △ | － | IsCommandEnabled，dispatchPageCommand |
| Developer › Allow JavaScript from Apple Events | △ | △ | △ | △ | △ | main_menu_builder.mmのアプリ設定 |
| Spaces › New Space…，Rename Space，Space Settings… | ○ | ○ | － | － | － | refreshSpacesMenu，validateMenuItem |
| Spaces › Next Space，Previous Space，各Space名 | △ | △ | － | － | － | showAdjacentSpace，refreshSpacesMenu |
| Spaces › Manage Spaces… | ○ | ○ | ○ | － | － | workspaceMenuTarget |
| Tabs › Next Recent Tab，Previous Recent Tab | △ | △ | △ | － | － | cycleTabsの候補 |
| Tabs › New Folder | ○ | ○ | － | － | － | performWorkspaceCommand，privateWorkspaceCommands |
| Tabs › Rename，Delete Folder | △ | △ | △ | － | － | organize，canDeleteOrganizeFolder（私用のDelete Folderは無効） |
| Tabsの残りの全項目 | － | － | △ | △ | － | selectedIsVisible，addSplitViewTarget，canFocusPane，IsCommandEnabled |
| Window › Downloads | ○ | ○ | △ | － | － | SidebarView.canShowDownloads，workspaceMenuTarget |
| Window › Extensions | ○ | ○ | ○ | ○ | ○ | openSettingsPage |
| Window › Name Window…，Task Manager | ○ | ○ | △ | △ | △ | IDC_NAME_WINDOW，IDC_TASK_MANAGER_MAIN_MENU |
| Window › Minimize，Zoom，Show As Tab，Bring All to Front，各ウィンドウ名 | △ | △ | △ | △ | △ | AppKitのウィンドウ操作と対象窓 |

プライベート窓の「空」は初期タブのある状態を指す．Chromiumの `browser_commands.cc` の `OpenEmptyWindow` は `Show()` より先にタブを追加し，Araratは最後のタブを閉じると窓も閉じる．作成・終了中にタブ0件でキーを受け取る場合は未確認である．Little Windowは `openLittleWindow` がページを開くpopupで，Settingsは [SettingsWindow](../macos/Sources/AraratUI/SettingsWindow.swift) がキーを受け取る．
