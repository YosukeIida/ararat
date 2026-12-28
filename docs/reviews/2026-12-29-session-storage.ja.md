# TASK-310 の分割案

0e0db9974 と TASK-307 の patch を適用した Chromium 159 を調査した．以下は実装前の見積もりで，行数はテストを除く追加行の概算である．両単位の検証が完了するまで製品に入れない．0.0.16 は対象外とする．

## 1．通常プロファイルの復元と削除（約270行）

- 約50行．engine/ararat/ararat_tab_history.mm:48–65,319–345 で既定パーティションの ID を取得し，engine/ararat/ararat_history_files.cc:160–212 で履歴に含める．既存ファイルは ID なしとして読む．現在は末尾に余分なデータがあるとファイルを削除する．旧版への切り戻しも考慮して，既存の SerializedNavigationEntry の extended_info_map を優先して検討する．Ararat の DB に足すと移行と FFI を介した ID の受け渡しが必要になる．プロファイル別の履歴ファイルなら ID はエンジン内に閉じ，DB と同期を変更せずに済む．
- 約90行．core/ararat-core/src/edit.rs:1778,1849–1883 の履歴削除と core/ararat-ffi/src/lib.rs:1117–1139 の未完了の削除を考慮し，通常の Open と Unloaded だけをプロファイル別に列挙する．Archive 配下の子も除く．macos/Sources/Ararat/main.swift:1730–1748 のストア初期化と engine/ararat/ararat_tab_history.mm:225–240 のプロファイル読み込みの両方を待つ．遅れて読み込むプロファイルにも同じ処理を行う．履歴だけでは，閉じてから削除完了までにクラッシュしたタブを判別できない．
- 約130行．有効な履歴の ID をすべて収集し，重複や不正な ID を除き，ハンドルを再取得してから掃除する．途中で終了した場合は次回に列挙からやり直す．engine/ararat/ararat_main.mm:772–779 と engine/patches/ararat/browser-window-factory.patch:26–27 により，Chrome の標準起動と復元完了時の掃除には依存できない．content/browser/dom_storage/dom_storage_context_wrapper.cc:205–217,344–354 のサービス再接続時の掃除にも注意する．components/services/storage/dom_storage/session_storage_impl.cc:448–469 では掃除は一度しか実行されない．TASK-307 の chrome/browser/profiles/profile_impl.cc:1342–1373 の判定を使い，復元しない場合も掃除を起動して DB を開く．同 session_storage_impl.cc:706–758 では DB を開く時に初めて起動時消去が実行される．
- Chrome は chrome/browser/sessions/session_service_base.cc:290–317 と components/sessions/core/session_service_commands.cc:926–932,1233–1236 で ID と保持を管理する．chrome/browser/sessions/session_restore.cc:1182–1188 で再取得し，chrome/browser/ui/browser_tabrestore.cc:71–82 で SessionStorageNamespaceHandleMap に登録する．Ararat は macos/Sources/AraratKit/EngineAdapter.swift:820,2261–2265 から engine/ararat/ararat_window_host.mm:4922–4928,5006–5015 に進み，現在は nullptr を渡す．取得失敗時は空で開く．同じ ID は同時に一つの WebContents にだけ渡す．同ファイル:5257 の置換時にも所有者を更新する．
- 休止中はハンドルを維持し，閉じた時と Archive に移した時は保持を解除する．content/browser/dom_storage/session_storage_namespace_handle_impl.cc:91–120 と components/services/storage/dom_storage/session_storage_impl.cc:269–277 が削除を実行する．macos/Sources/Ararat/main.swift:2721–2747,2968 の ⇧⌘T は Chrome と異なり空で開く．
- engine/ararat/ararat_privacy.mm:171–185 のサイトデータを含む閲覧データ消去と engine/ararat/ararat_site_settings.mm:335–344 のドメイン別消去は，content/browser/storage_partition_impl.cc:343–365,469–480,3171–3186 で対象を絞る．components/services/storage/dom_storage/session_storage_impl.cc:291–358 は全名前空間のメタデータを列挙し，未ロードでも該当キーを DB から削除する．実機では各操作の後で休止解除と再起動の両方を試し，対象外のサイトは残ることも確認する．履歴のみの消去とは区別する．

## 2．複製時点の独立した写し（約170行）

- 約55行．core/ararat-core/src/edit.rs:472–522 はフォルダと分割を含めて新しい ID を割り当て，複製先を Unloaded にする．core/ararat-ffi/src/lib.rs:1347–1355 が返すスナップショットには元と先の対応がない．複製した各タブの item ID の対応を macos/Sources/AraratUI/WorkspaceAdapter.swift:518–519 からエンジンへ渡す．同期には載せない．
- 約65行．Chrome は chrome/browser/ui/browser_commands.cc:398，content/browser/web_contents/web_contents_impl.cc:4510–4524，content/browser/renderer_host/navigation_controller_impl.cc:3097–3115 を経て各名前空間を Clone する．content/public/browser/session_storage_namespace_handle.h:22–40 には Clone がない．内部の Clone が使う kImmediate は components/services/storage/dom_storage/session_storage_impl.cc:174–181 で未ロードの複製元を空として扱う．再起動後に一度も表示していないタブも複製できるよう，メタデータの読み込み後に写しを作る経路を用意する．
- 約50行．複製先の初回表示まで遅らせると，途中の変更や元の削除が反映される．複製時に写しと履歴を関連付け，保存中の初回表示，削除，プロファイルの読み込みとの順序を管理する．

## 検証計画

第1単位では再起動，休止と再開，閉じて再オープン，Open a new window，設定変更，プライベートと guest，別プロファイル，同じ item の同時表示，消去2経路，収集中断と再試行，未使用領域の回収を browser test で確認する．第2単位では live と未表示の休止タブをそれぞれ複製し，元の変更・削除後にも複製時点の値が残ることを確認する．現時点ではソースの調査のみで，いずれも未検証である．
