# APIキーがないときのSafe Browsingの通信（TASK-285）

AraratのmacOS版では，APIキーが空文字列か `dummytoken` なら，全プロファイルでSafe Browsingを無効にする．ダウンロードの照会を含め，一般ユーザー向けの照会や報告を開始しない．保存済みのリストも照合しないため，過去の一致に基づく警告は出ない．ファイル種別による端末内の警告とmacOSの隔離属性は維持する．

## 無効にする箇所

Chromium 158.0.8127.107の `components/safe_browsing/core/common/safe_browsing_prefs.cc` では，`kSafeBrowsingEnabled` の既定値が真，`kSafeBrowsingEnhanced` が偽である．`engine/args.gn` でキーを指定しなくても標準保護が有効になっていた．`google_apis/default_api_keys-inc.cc` の未設定値は `DefaultApiKeys::kUnsetApiToken`（`dummytoken`）である．`DownloadProtectionDelegateDesktop` の `ConstructDownloadRequestUrl` はこれをクエリに付け，空文字列ならキーを省いて同じ宛先を返す．

`disable-keyless-safe-browsing.patch` は `IsSafeBrowsingEnabled` で設定とキーの両方を確認する．`ApiKeyCache::HasAPIKeyConfigured` は未設定値しか除外しないため，`GetAPIKey().empty()` も確認する．`GetSafeBrowsingState` の標準保護の判定もこの関数を通す．拡張保護と拡張レポートの判定は元からこの関数を通る．保存済みの設定は書き換えない．

`SafeBrowsingServiceImpl::RefreshState` は有効なプロファイルがなければ `Stop(false)` を呼ぶ．`ServicesDelegateDesktop::RefreshState` はダウンロード保護を無効にする．通信開始後にローダーを破棄すると，呼び出し元によっては応答や再試行を待つ．サービスが無効なときの既存の応答を使うため，開始前に判定する．

## 通信経路

表は修正前のAraratの標準保護を基準とする．新規プロファイル，ブラウザへのGoogleログインなし，企業ポリシーなしを想定した．「可能」はコード上の到達条件であり，送信やサーバーの応答を実測した結果ではない．`components/safe_browsing` と `chrome/browser/safe_browsing` で通信の宣言，URLの組み立て，ローダーの作成，別サービスへの委譲を調べた．ソースの識別子は158に合わせた．159.0.8154.112でも送信先と新規パッチの適用を確認した．

| 経路と送信先 | 修正前の既定での動作と送信内容 | キーがない場合の判定と根拠 |
|---|---|---|
| V4の一覧更新 `safebrowsing.googleapis.com/v4/threatListUpdates:fetch` | 停止済み．クライアント情報，一覧の種類と更新状態 | `stop-keyless-safe-browsing-updates.patch` が `V4UpdateProtocolManager::ScheduleNextUpdateWithBackoff` で両方の未設定値を除外する． |
| V4の一致確認 `fullHashes:find`，V5の `hashLists:batchGet` と `hashes:search` | V4は保存済みの一覧と一致し，キャッシュで判定できないとハッシュの先頭などを送信し得た．V5は `kLocalListsUseSBv5` が既定で無効．一覧の版やハッシュの先頭を送る． | V4更新のパッチは適用されない．`SBProtocolManagerUtil::ComposeUrl` とV5のURL生成では空のキーを省くだけだった．修正後は `SBLocalDatabaseManager::StartOnUIThread` に進まない． |
| 拡張機能の `clientreport/crx-list-info` | 保存済みリストに一致し，状態が不明なら拡張機能IDを送る．`kExtensionBlocklistSkipNetworkQuery` は全長ハッシュの照会を省く． | `CheckExtensionIDs` は無効時に真を返し，`extensions/browser/blocklist.cc` が空集合を返す．`BlocklistStateFetcher::SendRequest` に進まない．Omahaの更新応答は別経路． |
| `sb-ssl.google.com/safebrowsing/clientreport/download` | 実行ファイルやDMGなどの取得時に送信可能．URL，参照元の連鎖，ファイル名，サイズ，ハッシュ，署名やアーカイブの情報．File System Accessの書き込みも対象． | 従来はキーの有無を問わず `CheckClientDownloadRequestBase` で送信できた．修正後は `DownloadProtectionDelegateDesktop` のURL，ファイル，書き込みの各判定が偽になる． |
| 同ホストの `clientreport/login` | 保存済みパスワードの再利用などで送信可能．ページURL，入力欄の有無，再利用した認証情報の種類など．パスワードそのものは含まない．入力欄へのフォーカスは拡張レポートが必要． | `GetPasswordProtectionRequestUrl` の空文字列の検査は `DCHECK` だけだった．修正後は `ChromePasswordProtectionService::IsPingingEnabled` が偽になる． |
| 同ホストの `clientreport/phishing` | 判定モデルが使え，疑わしいと判定した場合などにURL，ページの特徴量，スコアを送信可能．モデルの配布状況は未確認． | キーは任意のクエリだった．`ClientSideDetectionServiceBase::OnPrefsUpdated` がサービスを無効にする． |
| `safebrowsing.google.com/safebrowsing/clientreport/realtime` | 既定では無効．拡張保護かURLに関連付けた匿名データ収集への同意がある場合にURL，参照元，ページ読み込みトークンなどを送る． | `RealTimePolicyEngine::HasPrefPermissionsToPerformFullURLLookup` はキーを検査しない．修正後は一般ユーザーの `ChromeContentBrowserClient::GetSafeBrowsingUrlCheckerDelegate` が空になる． |
| ハッシュの即時照会とOHTTPの鍵 | Chromeブランドの条件を満たさない．有効なら `www.gstatic.com` で公開鍵を取得し，`ohttp-relay-safebrowsing-chrome.google.fastly-edge.com` 経由でハッシュの先頭を送る． | `hash_realtime_utils::DetermineHashRealTimeSelection` がブランドと保護状態を判定する．`OhttpKeyService` も同じ判定を使う． |
| `clientreport/crx-telemetry` | 既定では無効．拡張保護では拡張機能の一覧，版，権限や動作の記録を送る． | `ExtensionTelemetryUploader` はキーを要求しない．`ExtensionTelemetryService::SetEnabledForESB` に偽を渡す．企業向けの報告は別に判定する． |
| `clientreport/malware` のダウンロード警告，復元，API操作 | 標準保護でも危険なURL，または危険判定とトークンがある場合などに送信可能．URL，判定，利用者の操作を含む．開封，自動削除，プロファイル終了には拡張レポートが必要． | `ShouldSendDangerousDownloadReport` が無効時に偽を返す．次回起動時も `ChromePingManagerFactory::ShouldSendPersistedReport` が偽になる． |
| 同じ報告先への警告画面，ページ操作，通知の許可，サービスワーカー，判定の不一致 | 既定では無効．URL，参照元，操作の回数や時刻，許可したオリジン，表示時間，スクリプトのURLなど． | `PingManager::ThreatDetailsUrl` 自体にキーの検査はない．`TriggerManager`，`SendPhishyInteractionsReport`，`MaybeSendNotificationsAcceptedReport` は拡張レポート，`NotificationTelemetryService` と即時照会の比較は拡張保護に依存する．`ThreatDetailsCache` はキャッシュだけを読む． |
| `uploads/chrome` と `uploads/consumer` | 既定では無効．フィードバックやクラウドスキャンではファイル本体と検査情報を送る． | `MaybeBeginFeedbackForDownload` は拡張レポートを要求する．`CheckClientDownloadRequest::ShouldPromptForDeepScanning` はサーバーの応答を必要とする．`GetConsumerAuthResult` は拡張保護かGoogleアカウントの高度な保護を要求する． |
| `clientreport/incident` | 停止済み．端末や拡張機能の異常の記録 | ungoogledの `safe_browsing-disable-incident-reporting.patch` が収集を無効にし，送信先にも `trk:268:` を付けている． |
| アカウントのトークンと `history.google.com/history/api/lookup?client=aesb` | 既定ではGoogleのブラウザアカウントがない．ログイン時はアカウントの保護状態を確認し，照会にOAuthアクセストークンを付ける場合がある． | `SafeBrowsingPrimaryAccountTokenFetcher`，`AdvancedProtectionStatusManagerDesktop`，`TailoredSecurityService` はIdentityManagerを使う．アカウント自体の照会はAPIキーと独立する．`disable-gaia.patch` が止めるのは `GaiaAuthFetcher` の通信である．この2ディレクトリにTrust Tokenの独立した発行要求は見当たらない． |
| 企業向けのURL照会，ファイル検査，拡張機能や警告の報告 | 既定では無効．管理設定次第でURL，管理トークン，ファイル，イベントを送る． | `CanPerformEnterpriseFullURLLookup` の `enterprise-safebrowsing.googleapis.com` または `/enterprise/url/report`，企業コネクタの `uploads/scan` や報告は管理ポリシーによる．一般ユーザーのAPIキーの有無では止まらない． |

ungoogledの `block-requests.patch` は上記の送信箇所を変更していない．Androidの `androidchromeprotect.pa.googleapis.com/v1/download` はmacOSのビルド対象外である．利用者が開くページ，Web Store，コンポーネント更新も今回の制御の対象外である．

## 呼び出し元への応答

- `ChromeDownloadManagerDelegate::CheckDownloadUrl` は `NOT_DANGEROUS` で応答する．`DownloadTargetDeterminer::DoCheckVisitedReferrerBefore` は引き続き `GetDangerLevel` で種類，操作，参照元の訪問履歴を確認する．警告を抑制する `kSafeBrowsingNoProtectionSuppressWarnings` は既定で無効である．
- 企業の検査指定がない場合，`MaybeCheckClientDownload` は偽を返す．`IsDownloadReadyForCompletion` は同期的に完了できる．危険判定を復元する場合は `OnContentCheckCompleted` と `CompleteDownload` に進む．`CheckFileSystemAccessWrite` は `UNKNOWN` を返す．隔離属性を扱う `components/services/quarantine/quarantine_mac.mm` は変更しない．
- `SkipCheckChecker::CheckOriginalUrl` は照会を省く旨を返す．データベースを停止するときは `RespondSafeToQueuedAndPendingChecks` が処理中の照会に応答する．フィッシング判定は無効時に偽を返し，`MaybeStartOtpPhishingRequest` もデータベースが未準備なら偽を返す．`PermissionRevocationRequest` は `PERMISSION_NOT_REVOKED` で応答する．

## 検証とTASK-171への引き継ぎ

158の設定判定とダウンロードの判定関数を抽出し，対象ファイルを模した単体試験でキー3通りと設定2項目の真偽を組み合わせた．修正前は12条件中4条件で未設定でも照会を許可し，修正後は12条件とも期待値と一致した．

`browser_tests` の `Ararat/KeylessDownloadBrowserTest.NoGoogleRequests/*` は両方の未設定値で `unsigned.exe` と `signed-archive.dmg` をローカルサーバーから取得する．各ダウンロードの完了，NetLogに取得元の要求があること，`google.com` とそのサブドメインおよび `safebrowsing.googleapis.com` への要求が0件であることを検査する．両形式とも `download_file_types.asciipb` の `FULL_PING` に該当する．既存の `DownloadProtectionServiceBrowserTest` のZIP，RAR，DMGの検査10件は照会データの生成を前提とするため，テスト用のキーを明示した．V4更新の `NoRequestsWithoutKeyAcrossRestarts` は引き続き更新処理単体を検査する．

158の固定ソースから全パッチを再適用し，`manifest_record` と `series-check --release` で記録の一致を確認した．158と159で変更したC++の2ファイルはそれぞれのコンパイルオプションで構文検査を通過した．Chromiumの設定試験のうち，`SafeBrowsingPrefsTest.EnhancedProtection` や `GetSafeBrowsingExtendedReportingLevel` はキーを使える状態を前提とする．これらを検査するときは `components_unittests` のプロセスに限り `GOOGLE_API_KEY=test-key` を指定する．

実際の通信と保存結果はエンジンのビルド後に上記のブラウザ試験で確認する．端末内の警告は `DownloadTest.DownloadDangerousBlobData`，隔離属性はVMの `private-downloads` で通常・プライベート両方のテキストとZIPを確認する．

TASK-171で一覧更新を採用する場合は，そのキーをChromium共通のキーと分けることを勧める．現状で `GOOGLE_API_KEY` などに別の値を設定すると，共通の有効判定を通り，ダウンロードなどの照会も再開し得る．一覧更新と一致確認だけを採用する場合は，その2経路だけを有効にし，同じNetLog試験でファイルの情報が送られないことを再確認する．
