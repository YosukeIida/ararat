# タブに付くダイアログの親ウィンドウと表示条件

## HTTP警告が停止する経路

Chromium 158.0.8127.107の `BrowserWindowFeatures` は `BrowserElementsViewsImpl` を生成する．Chromeは `BrowserView` で `Init(this)` を呼ぶが，AraratのページはAppKitのビューで，この呼び出しを通らない．そのため `GetPrimaryWindowWidget()` は常にnullを返す．終了時の `TearDown()` は既に `TearDownPreBrowserWindowDestruction()` が呼ぶ．

HTTPSへの昇格が失敗し，警告が有効な場合，`HttpsUpgradesNavigationThrottle` がHTTPへの遷移を中止して空のページを返す．`HttpsOnlyModeTabHelper::DidFinishNavigation` はメインフレームでフォールバック中の非暗号化URLを検出し，タブとコントローラが残っていれば `AskBeforeHttpDialogController::ShowDialog` を呼ぶ．通常窓，プライベート窓，Little Window，Peekとも `TabModel` が `TabFeatures::Init` を通る．修正前は `CreateAndShowDialog` から `CreateTabScopedDialog` に入ると，リリース版でも `CHECK(host)` で停止する．漏えいパスワード，住所編集，カード認証，ChromeWebUIDialogも `CreateAndShowDialog` を呼ぶ．

### 昇格と警告の条件

- `chrome_features.cc` の `HttpsUpgrades`，`HttpsFirstBalancedMode`，`HttpsFirstBalancedModeAutoEnable`，`HttpsFirstModeIncognito` と `components/security_interstitials/core/features.cc` の `HttpsFirstDialogUi` は既定で有効である．`browser_ui_prefs.cc` の `https_only_mode_enabled` と `https_first_balanced_mode_enabled` は既定でfalseだが，両方とも未設定なら `IsBalancedModeEnabled` が自動で有効にする．どちらかを明示すると設定値を使う．プライベート窓は通常プロファイルのprimary OTRで，`https_first_mode_incognito_enabled` も既定でtrueである．
- `https_upgrades_interceptor.cc` は最外部のメインフレームのHTTP GETを対象とする．localhostとループバックは除外する．通常のBalancedとプライベートでは，単一ラベル，未知のTLD，非公開IP，既定以外のポート，明示的に昇格を除外した遷移も対象外になる．公開IPは一律には除外しない．Strictでは後者の例外を適用しない．HSTS，HTTP許可済みホスト，管理者の許可リスト，名前解決失敗など一時的なネットワークエラーではこの警告を再現できない．
- `https_first_mode_settings_tracker.cc` のサイト別の判定は既定で有効で，未設定かつ非管理のプロファイルで，既定ポートの公開ホストのHTTPSスコアが80以上，HTTPスコアが1以下なら有効にする．HTTPSが75以下またはHTTPが5以上になると解除する．プロファイル単位の `HttpsFirstModeV2ForTypicallySecureUsers` は既定で無効である．有効時は作成から15日以上，観測7日超，直近7日のフォールバックが2件以下，最後のフォールバックから1日超，合計スコア50以上，直近15日の遷移1500件以上が条件になる．新規プロファイルでの再現にこの履歴は不要である．

## ルートビューでInitした場合の影響

`BrowserElementsViews::From(browser)` は初期化前からオブジェクトを返す．変わるのは親widgetと検索用コンテキストである．同じ窓の複数のBrowserが同じコンテキストを持つと，`From(view)` は一致した最初のBrowserを返す．`Init` だけではChrome固有のビューや検索用コールバックは増えない．次の表はChromiumの製品コードの直接の参照先を用途別にまとめた．

| 参照先 | Initした場合 |
| --- | --- |
| TabDialogManager，PasswordChangeUiController | 親の取得，作成，アクティブ状態の判定，画面座標への変換，移動先への付け替えに同じwidgetを使える．非表示の判定は別に必要になる． |
| FedCmAccountSelectionView，LensのOverlayBaseController，ReadAnythingSidePanelController，ContextualTasksPanelHostDesktop | `kActiveContentsWebViewRetrievalId` は未登録のままである．FedCMのアンカーはnullのままで，LensのCHECKや他のWebView参照も解消しない． |
| GlicFocusedBrowserManagerImpl，BookmarksPageHandler，Lens，ToastController | 最小化の監視，メニューの親，フォーカス操作には実際のwidgetが渡る．ToastのTopContainerとMultiContentsViewは存在しない． |
| BrowserWindowFullscreenController，SecurityDialogTracker，IdleBubble，VerticalTabStripStateControllerImpl | フレーム検索，セキュリティダイアログの列挙，バブル検索，イベント通知が窓共通のコンテキストを使う．別プロファイルの同じ識別子も検索対象になる． |
| VoicePlateController，SessionUiImpl，SidePanelCoordinator，ContextHighlightWindowFeature，AiOverlayDialogControllerViews，LensOverlayHomeworkPageActionController，OrganizerPanelHost | TopContainer，SidePanel，オーバーレイ，アドレスバー，タブストリップは生成されない．ContextHighlightのホスト必須経路には `CHECK(host_view)`，Organizerのタブストリップ必須経路には `NOTREACHED` が残る． |
| BrowserView，AppMenuButton，OmniboxPopupFullPresenter，Autofillのpopup_view_utils，ChromeOSのImmersiveModeとSharingHub，WindowsのUpgradeNotificationController | Chrome固有のビューまたは別OSの経路である． |
| BrowserViewLayout，FindBarHost，ImmersiveModeControllerMac | 同名の `GetHostWidget` はレイアウトまたは検索バーのメソッドで，タブダイアログとは独立している． |

## 修正と検証の範囲

`TabDialogManager` がAraratの窓の `GetNativeWindow()` から親widgetを取得する．タブごとの `AraratModalDialogHost` がPeekと分割を含むページの位置を返す．Spaceやプロファイルの変更はタブストリップの選択変更を伴わず，Peekは昇格までタブストリップに入らない．このため `WasShown` と `WasHidden` によるWebContentsの表示通知を使う．移動時はHTTP警告を非表示にして元の親から外し，挿入先で親，位置の監視，ページの入力制限を設定し直す．FedCMは移動時に閉じる．バブルには親のルートビューを渡し，実際のページの右上への配置はChromiumに任せる．モーダルはページの中央に配置する．

修正前後の関数を抽出して窓とタブを模擬した試験では，修正前は `CHECK(host)` で停止し，修正後は同じ窓の2プロファイル，移動先，非表示，最小化，復帰，削除を確認した．FedCMは通常，左右の分割，Peekを模擬した4種類のページ領域で，バブルの左右の配置とモーダルの中央配置を確認した．実際のエンジンの動作は[VM手順](../vm-checks.md#tab-dialogs-on-an-http-only-site)で確認する．
