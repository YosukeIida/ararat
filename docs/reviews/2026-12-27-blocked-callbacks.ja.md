# 通信を止めたときの応答と再試行（TASK-281）

Chromium 158.0.8127.107 で，`block-requests.patch` の全9ファイル，12個の差分を，呼び出し元が待つ処理ごとにまとめた．表の「修正前」は [TASK-280](2026-12-27-close-twice-ntp.ja.md) までの Ararat のパッチを含む．原本の冒頭にある discards のグラフとプロモーションには，この版で該当する差分がない．

| 原本の変更箇所 | macOS 版での到達条件 | 修正前の応答と待つ処理 | TASK-281 の対応 |
|---|---|---|---|
| `OneGoogleBarLoaderImpl::Load` | `chrome://new-tab-page/` の Google bar の iframe | 原本では `UntrustedSource` が応答を保留する．既存の `complete-blocked-google-bar.patch` が `TRANSIENT_ERROR` と `std::nullopt` を返し，監視先に通知して空の HTML を返す． | 完了するため変更なし． |
| `ProfileResetter` のコンストラクタ | `chrome://settings/` から設定をリセット | ブランド別設定の取得処理を作らない．`ResetSettings` は取得中の場合だけ待つ．既定値で `ResetSettingsImpl` に進み，完了時に応答する． | 待機なし．変更なし． |
| `SpellcheckHunspellDictionary::DownloadDictionary` | macOS のスペルチェックからは到達しない．自動取得の分岐も，設定の再試行ボタンもビルドから外れる． | 原本は失敗を通知しない．Hunspell 辞書が必要な構成なら，辞書ファイルがない場合に監視先がダウンロード結果や初期化の通知を受け取れない． | 到達しないため変更なし． |
| `HashAffiliationFetcher::StartRequest` と `DeadStartRequest` の宣言（.cc，.h） | パスワードの保存に伴う先読み，パスワード変更先の照会など．出荷時のキー未設定では取得処理を作らない．環境変数 `GOOGLE_API_KEY` などでキーが設定されると到達する． | 原本はコールバックを破棄する．先読みは実行中のままになり，直接照会では `AffiliationFetcherManager` に取得処理が要求ごとに残る．変更先 URL や関連付けの更新完了も返らない． | `IsFetchPossible()` を常に偽にした．直接照会には既存の失敗応答を返し，先読みは開始しない． |
| `NtpBackgroundService::FetchCollectionInfo` | 新しいタブのカスタマイズボタンは非表示だが，`chrome://customize-chrome-side-panel.top-chrome/` を直接開くと背景一覧を要求する．もう一つの呼び出し元 `NtpThemeCollectionBridge` は Android 専用． | 原本は通知しない．`CustomizeChromePageHandler` が最初の要求を1件保持し，ページの `getBackgroundCollections()` の Promise が未解決のまま残る．同じハンドラの追加要求には空配列を返す． | `ERR_BLOCKED_BY_CLIENT` を記録し，空の一覧を通知する．最初の要求から完了する． |
| `RankerURLFetcher::Request` | `toggle-translation-via-switch.patch` が `TranslateRankerImpl` の判定と適用を両方無効にするため，翻訳候補の判定モデル用ローダーを作らない． | 仮に呼ばれても `false` を返し，`RankerModelLoaderImpl` は `FINISHED` に遷移する． | 到達しないため変更なし． |
| `UpdateCheckerImpl::CheckForUpdates` | 自動確認と `chrome://components/` の手動確認 | 原本では更新確認のコールバックが返らない．既存の `restore-component-updater.patch` が早期リターンを削除し，通常の通信と成功・失敗の応答を復元している． | 既存の更新確認と頻度を維持． |
| DevTools の `WebCustomData.ts`（import，コンストラクタ，`create`，型定義） | Elements の Styles で CSS プロパティの説明を表示するとき | 外部の CSS データを取得せず，空のデータと解決済みの `Promise.resolve()` を使う． | 待機なし．変更なし． |

## 到達条件と再試行

macOS では `components/spellcheck/spellcheck_build_features.gni` と生成済みの `spellcheck_buildflags.h` で `USE_BROWSER_SPELLCHECKER=1`，`USE_RENDERER_SPELLCHECKER=0` を確認した．`Load` は macOS の `NSSpellChecker` に対応言語を問い合わせる．非対応でも `PlatformSupportsLanguageComplete` から辞書ファイルを探す分岐はコンパイルされない．`RetryDownloadDictionary` を呼ぶ設定画面のボタンも `spell_check_page.html.ts` の `not is_macosx` の内側にある．

関連付けの先読みは `PasswordAffiliationSourceAdapter` から `AffiliationPrefetcher` に届く．`AffiliationBackend::OnCanSendNetworkRequest` は取得不可なら偽を返し，`AffiliationFetchThrottler` は `IDLE` に戻る．失敗後に `RetryRequestIfNeeded` を呼ぶ経路に入らない．`StartRequest` 内で同期的に失敗を返すと，マネージャーが取得処理をリストに追加する前に削除処理が走り，先読みの状態もまだ `FETCH_IN_FLIGHT` になっていない．このため，作成可否を判定する共通の箇所で止めた．

直接照会ではファクトリが空のポインタを返し，`Fetch` が空の `FetchResult` で応答する．`FetchChangePasswordURL` は空の URL を返し，`UpdateAffiliationsAndBranding` は完了処理を実行する．いずれも失敗を理由に再取得しない．Ararat は `chrome://password-manager/` を独自の設定画面に転送する．一方，`https://passwords.google.com` などから `/.well-known/change-password` へのリンクを開くと，Chromium の `WellKnownChangePasswordNavigationThrottle` が変更先を照会し得る．サイトがこの URL に対応していない場合も，関連付けの照会だけのために最大2秒のタイムアウトを待たずに済む．

背景一覧は `app.ts` の `showEditTheme_` の初期値が真で，`categories.ts` のコンストラクタが1回要求する．`OnCollectionInfoAvailable` は保留中のコールバックを消費する．空配列ではプレビュー画像を作らず，再取得もしない．画面の一覧の初期値も空配列なので，表示上の変化やページ全体の読み込み停止は確認していない．

## 検証

通信開始部分をスタブに置き換え，取得可否，ファクトリ，マネージャーの失敗分岐と背景一覧の通知部分を抽出した C++ 試験で，各条件を2回ずつ呼んだ．キーの有無はスタブで切り替えた．

| 条件 | 修正前 | 修正後 |
|---|---|---|
| 関連付け，キーなし | 失敗応答2回，残留0件，先読み不可 | 同左 |
| 関連付け，キーあり | 応答0回，残留2件，先読み可 | 失敗応答2回，残留0件，先読み不可 |
| 背景一覧 | 通知0回，通信開始0回 | 空の一覧の失敗通知2回，通信開始0回 |

呼び出し元の分岐も抽出して2件を検査した．同じ `CustomizeChromePageHandler` に2回要求すると，修正前は2回目だけが完了し，1件が保留された．修正後は2回とも空配列で完了し，保留も通信開始も0件だった．キーありで先読みが必要な場合，`OnCanSendNetworkRequest` の戻り値を受けた直後の状態は `FETCH_IN_FLIGHT` から `IDLE` に変わった．

固定した Chromium と DevTools の対象ファイルに `series` を順に適用し，`manifest_record` と `series-check --release` で記録を照合した．変更した製品と試験の C++ 計4ファイルは Chromium のコンパイルオプションで構文検査を通過した．再試行は呼び出し経路と取得可否で確認した．実時間での通信計測はしていない．

エンジンのビルド後に親が `components_unittests` で `AffiliationFetcherManagerBlockedTest.ChangePasswordLookupFinishesWithKey` と `NtpBackgroundServiceTest.BlockedCollectionsReturnEmptyEachTime` を実行する．VM の `urlfield` と `screen-urlfield` は内部 URL を開けること，`passwords` は設定への転送と保存操作を確認する．これらの VM 試験だけでは Mojo の応答回数やキー設定時の取得処理の残留は判定できない．
