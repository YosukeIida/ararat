# 通常窓で ⇧⌘W が Today のタブを Archive に移す原因

File メニューの Close Window のアクションは赤いボタンと同じ `performClose:` である．一方，キー入力では Chromium の `MenuCommandForKeyEvent` がこのアクションを `IDC_CLOSE_WINDOW` に変換する．[⌘W の割り当ての修正](2026-12-27-close-tab.ja.md)後も，Close Window 自体の処理が残っていた．

修正前は `HostNativeWidgetMac::ExecuteCommand` から表示中のプロファイルの `Browser` にコマンドが渡り，`chrome::CloseWindow` → `AraratBrowserWindow::Close` → `RequestClose` → `UnloadController::OnWindowClosing` → `CloseAllTabs` と進んだ．`closing_window_` も `closing_all_` も立っていないため，`stripChanged` がタブの消失を `Chrome` として通知し，`Live::apply` が各行に `close_item` を適用した．通常窓は最後の `Browser` がなくなっても空のまま残る．

## 操作ごとの経路

| 操作 | 処理 |
| --- | --- |
| 通常窓の ⇧⌘W，空の窓で Close Window に割り当てた ⌘W | `ARWindowHost.dispatchWorkspaceCommand:keyEvent:` で `IDC_CLOSE_WINDOW` を受けて `performClose:` を呼ぶ．表示中の `Browser` がなくキーがメニューに渡る場合も同じアクションになる． |
| 赤いボタン，File → Close Window | `performClose:` → `windowShouldClose:` → `HostClientView::OnWindowCloseRequested`．`Browser` が 1 つ以上あれば `AraratWindowHostCore::Close` → `beginClosing` → `ConfirmClose`．空ならそのまま閉じる． |
| ダウンロード中の確認，入力中のページの確認 | 各プロファイルの `MaybeWarnBeforeClosing`，続いて `RunBeforeUnloadForShutdown`．Stay なら `CloseConfirmed(false)` が全プロファイルの確認状態をリセットし，どの `RequestClose` にも進まない． |
| 通常窓の終了確定 | 必要なタブを別の窓に引き継いでから全プロファイルに `RequestClose`．終了中のタブ削除通知を抑止し，`browserDestroyed:` で `Engine` として通知する．最後にウィジェットが閉じ，`Runtime.observeClose` が `willCloseNotification` を受けて `adapter.closeWindow` を呼ぶ． |
| タブのある窓の ⌘W | `IDC_CLOSE_TAB` → `close_tab` → `EngineAdapter.closeSelected`．選択中の行だけを閉じる． |
| Peek | ⌘W は `PeekController.performWorkspaceCommand` → `dismiss`．ページからの終了は `PeekContentsDelegate::CloseContents` → `closeFromPage`．窓を閉じたときは `observeClose` が Peek を解除する． |
| ⌘Q | `OnClosingAllBrowsers(true)` の通知で `closing_all_` を設定し，`BrowserCloseManager` が確認後に各 `Browser` を閉じる． |
| プライベート窓 | キーからの `IDC_CLOSE_WINDOW` は従来どおり Chromium に渡す．`stripChanged` が最後のタブの消失後に窓を閉じる． |
| ポップアップ，DevTools の独立窓，Little Window | `popup()` で通常窓の処理から除外する．最後の `Browser` の破棄時にウィジェットが閉じる．Little Window では `archivePageOnClose` が引き続き保存条件を判定する． |
| ページの `window.close()`，拡張機能の `chrome.tabs.remove` | 通常ページは `BrowserWebContentsDelegate::CloseContents` → `UnloadController::CloseContents`．拡張機能は指定した各 `WebContents` に `Close()` を呼ぶ． |
| `chrome.windows.remove` | `extensions/api/tabs/windows_api.cc` の `WindowsRemoveFunction::Run` が指定した Chromium の窓に直接 `Close()` を呼ぶ．その `Browser` の全タブが対象になる． |
| プロファイル削除 | `ararat_profile_deletion.mm` でダウンロードと beforeunload を確認し，`AraratReleaseProfileHosts` の後に対象の各 `Browser` に直接 `Close()` を呼ぶ． |

## 遅れて届く終了確認（TASK-196）

通常窓では全プロファイルのダウンロード警告を先に処理する．⌘Q では macOS の `shouldQuitWithInProgressDownloads` の後，`BrowserCloseManager` が各窓の `Browser` を作成順に確認する．どちらも `UnloadController` からタブごとに `DispatchBeforeUnload(false)` を呼ぶ．

1. 修正前はレンダラーが 500 ms 以内に応答しないと，`RenderFrameHostImpl::BeforeUnloadTimeout` が `SimulateBeforeUnloadCompleted(true)` で続行をキューに入れた．
2. その直後に確認が届くと，`RunBeforeUnloadConfirm` がタイマーを停止してもキューの続行は残る．続行を処理した後でも，レンダラー自身が始めたページ遷移と同様に，待機中のフレームがないまま確認を表示できた．別のタブや窓の確認中に，前のタブの Stay が届いても終了を取り消せない．負荷試験 43/c2 がこの順序だったかは未確認である．
3. 修正後は `TAB_CLOSE` の初回応答を最大 2 秒待つ．時間切れまたは Stay でブラウザが結果を確定した時点で，各フレームの未着の応答数を記録する．その応答に先行する確認は表示せず，応答も次の操作に渡さない．待ち時間の延長だけでは期限後の競合が残る．
4. Stay は通常窓の `CloseConfirmed(false)` または終了時の `CancelBrowserClose` に届き，それぞれ窓内の全プロファイルまたは全窓の確認状態をリセットする．`quit-cancel` は初回の確認を 750 ms 遅らせ，Stay 後に同じタブが残り，入力値を保持したページで再び確認が出ることを検査する．

## 残る一括終了経路

上表の拡張機能とプロファイル削除も使うため，`AraratBrowserWindow::Close` 自体は変更していない．以下は Chromium のソースで確認した経路で，Ararat の通常の画面からの到達性と Archive への影響は未検証である．

- `ui/cocoa/applescript/window_applescript.mm` のウィンドウへの close，`ui/browser_actions.cc` の `kActionCloseWindow`，`actor/tools/window_management_tool.cc` の `kClose` は対象の `Browser` を直接閉じる．
- `ui/browser_command_controller.cc` の `IDC_CLOSE_PROFILE` や企業ポリシーによるアイドル時の終了は，`lifetime/application_lifetime_desktop.cc` の `CloseAllBrowsersWithProfile` を通り，対象プロファイルの各 `Browser` を閉じる．
- バックグラウンド機能の終了メニュー（`background/extensions`，`background/glic`，`background/omnibox_everywhere`）には `CloseAllBrowsers()` を直接呼ぶ実装がある．事前に `OnClosingAllBrowsers(true)` がなければ通常の ⌘Q と同じ通知抑止は働かない．
- `ui/browser.cc` のデストラクタは削除予約なしで直接破棄された場合に `OnWindowClosing` を呼ぶ．`TabStripEmpty` からの終了は既にタブが 0 枚のため，今回の一括消失の起点にならない．
- `CloseAllTabs()` の直接呼び出しには，セッション終了時の強制終了，DevTools 自身の切り替え，Ararat の検査専用メソッドもある．通常窓の Close Window コマンドとは独立している．

## 検証

静的な経路検査は修正前に Chromium へのフォールスルーを検出し，修正後は通常窓で `performClose:` に到達することを確認した．SwiftPM は sandbox の初期化で停止したため，実機相当の検証は未実施である．

エンジン再ビルド後，VM の新しい一時領域で `--user-data-dir`，`--ararat-db`，`--use-mock-keychain` を指定して `--ararat-check=close-successor` を実行する．別プロファイルの空の `Browser` を残し，⌘W で B だけを閉じ，B を復元して ⇧⌘W を送る．窓と全 `Browser` が閉じ，Archive には C だけが残り，Dock からの再表示で Today に A と B が戻って B が表示されることを検査する．
