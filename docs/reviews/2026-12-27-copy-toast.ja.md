# TASK-267 コピー後の通知と BrowserView の有無

`RenderViewContextMenu` は画像と動画フレームのコピーをレンダラーに依頼し，リンクでは `ScopedClipboardWriter` に URL を渡してから通知する．`LinkToTextMenuObserver` も選択範囲への URL をコピーしてから通知する．4 経路とも controller の有無を確認し，通知の戻り値をコピーの条件にしない．

修正前は表示先がなくても `MaybeShowToast` が計測を進め，`ShowToast` が ID とタイマーを設定し，`CreateToast` で `CHECK_IS_TEST` に達した．実際の窓では計測，既存の通知の終了，キューへの追加より前に表示先を確認する．窓を渡さずに `CreateToast` をモックする Chromium の単体試験は従来どおり動く構成とした．キューから直接表示する `OnWidgetDestroyed` も表示先を再確認する．タブ切り替えとページ遷移は通知を消去し，全画面切り替えは既存の表示先を更新し，アドレスバーのポップアップはウィジェットの表示を切り替える．いずれも通知を新規作成しない．

`OnAutoSignin` は既定で有効な `kCredentialManagementUnifiedUi` で同じ入口に到達する．通知を表示しないとウィジェット終了のコールバックも発生しないため，パスワード側の `AUTO_SIGNIN_STATE` からの遷移は別途確認が必要である．実際の認証情報は使わず，検査では合成したフォームを渡す．

## TASK-269 にない候補

Chromium のソースと Ararat の処理からの判定である．VM では未確認．

| 場所 | 操作 | Ararat からの到達性 |
| --- | --- | --- |
| browser_actions.cc 2383，2400，2417 | 切り取り，コピー，貼り付け | Chromium の IDC_CUT，IDC_COPY，IDC_PASTE を直接実行すると CHECK_DEREF に達する．macOS の編集メニューは responder chain，ページの右クリックは WebContents を使うため，通常操作での可能性は低い． |
| browser_actions.cc 922，1600，2137，2268，2291 | JavaScript 最適化，Cookie，共有タブグループ，ツールバーへの固定と解除 | Chromium のページアクションやツールバーを使う．Ararat の操作からの呼び出しは未確認． |
| extension_popup.cc 303 | 拡張機能のポップアップ | Ararat が専用の View を設置し，API 経由では anchor が空なら拒否する．窓の終了と競合する場合は未確認． |
| download_toolbar_ui_controller.cc 547，704 | ダウンロードのバブル | Ararat は独自のダウンロード UI を使い，GetDownloadBubbleUIController は nullptr を返す．通常のダウンロードからは到達しにくい． |
| chip_controller.cc 719，zoom_bubble_manager_views.cc 27 | 権限チップ，ズーム表示 | 権限は Ararat のプロンプトを優先し，標準のチップと BrowserView 用のズーム表示には通常到達しない． |
| payment_handler_web_flow_view_controller.cc 1238 | 決済画面のページ情報 | 決済画面固有のアイコンが対象で，通常の窓に BrowserView がないだけでは発生しない． |

## TASK-269 の到達性

容量不足は StorageNotificationServiceImpl から最後にアクティブだった窓に届く．Cast の remoting は対象タブの窓を取得できると BrowserView を参照する．この 2 件は条件成立時の危険が高い．外部拡張の警告には GlobalErrorBubbleView の null 確認と WebContents を渡すインストール確認があり，extension_dialog_utils_views.cc 107 のオーバーロードへの到達は確認できなかった．

拡張機能の tabs.update は PinTab を呼べる．通常の窓は IDC_CLOSE_TAB を Ararat の close_tab に変換するため，固定だけでは browser_commands.cc 1527 への到達を示せない．ポップアップでの経路は未確認．メモリセーバーはページアクションを要する．リーディングリストは追加成功かつ通知機能が有効なら SidePanelUI を参照するが，Ararat の通常操作からの到達は未確認．
