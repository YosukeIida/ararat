# 設定画面の決定

[English](research.md) · [設計](plan.ja.md) · [仕様](spec.ja.md)

2026-12-14に承認された内容を`68143692`の`macos/Sources/AraratUI`と照合した．[U20との比較](../../docs/mock-parity.ja.md)と仕様の過去の検証記録は各時点の観測として残す．

| 決定 | 挙動と理由 | 根拠 |
| --- | --- | --- |
| SQ-1 | [Make Default](mock/index.html#General)は設定後に状態表示に替える．再実行しても状態は変わらない． | SettingsGeneral.swift |
| SQ-2 | 外部リンクには既にルールが適用されるため，[Air Traffic Control](mock/index.html#Air)の説明を現在形にする． | SettingsModel.swift，SettingsPane.swift |
| SQ-3 | [Clear…](mock/index.html#ConfirmSite)はサインアウトを伴うためサイト名を示し，取消を既定にする．権限のリセットは即時に適用する． | SettingsWebsites.swift，SettingsModel.swift，SettingsWindow.swift |
| SQ-4 | お気に入りへの言及は[確認画面](mock/index.html#DeleteSpace)に限る．固定タブ，Todayのタブとともにアーカイブに移ることを削除前に伝える． | SettingsWindow.swift |
| SQ-5 | [詳細](mock/index.html#FilteredDetail)と[追加](mock/index.html#Add)を開くと進む履歴が消え，一時的に1回分だけ戻れる．一覧の絞り込みを保ち，保存後に履歴から入力を再表示させない． | SettingsModel.swift，SettingsPasswords.swift |
| SQ-6 | [初期設定](mock/index.html#Create)には中継先，世代，運用者の公開鍵が必要である．同期項目の選択，サーバー変更，同期停止は未実装のため省く． | SyncSettingsPane.swift |
| SQ-7 | [Install](mock/index.html#EmptyExtensions)は1回の操作なのでボタンを使い，実行中はインストールのボタンを無効にする．スイッチでは有効と無効の切替に見える． | SettingsExtensions.swift，SettingsModel.swift |
| SQ-8 | [Passwords](mock/index.html#Passwords)にも高さ56ptの鍵の見出しと[ツールバーの表題](mock/index.html#SavedScrolled)を使い，スクロール後も画面名を示す． | SettingsPane.swift，SettingsWindow.swift |

[アーキテクチャ第7節](../../docs/architecture.ja.md)では左列は13項目でSync画面はないとし，U20の要約では同期を第8段階の予定とする．SettingsPane.swiftはSyncの画面と検索項目を登録しており，実際は14項目である．モックでは見出しのフェードの前後を示す．左列の行高26ptなどMacの寸法を採用し，システムの部品をCSSで表現する．

## 共通の窓の寸法

[SettingsPane.swift](../../macos/Sources/AraratUI/SettingsPane.swift)から画面のある14項目を取得する．[SettingsWindow.swift](../../macos/Sources/AraratUI/SettingsWindow.swift)では左列の行高を26pt，選択行の角半径を6pt，Aboutの見出しを26ptの太字に指定している．ほかの見出しにはSwiftUIの`.title.bold()`を使う．検証用のMacでImageRendererを使って「Settings Appearance Passwords」を計測すると，この指定とシステムフォントの太字22ptはともに333×26ptであった．21ptでは319×25pt，23ptでは348×27ptである．モックでは22ptとし，システムの書体が変わったときに再計測する．

[コマンドバー](../004-command-overlay/mock/index.html#Settings)と[設定](mock/index.html#Space)は窓枠と操作部品を共有する．コマンドの例にはスペース名とプロファイルだけを示す．更新後の再起動を促す[コマンド側の例](../004-command-overlay/mock/index.html#Ready)と[設定側の例](mock/index.html#Ready)ではAboutのカードも共有する．
