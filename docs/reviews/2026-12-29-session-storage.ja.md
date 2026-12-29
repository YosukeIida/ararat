# TASK-310a　タブの復元とsessionStorage

通常プロファイルで「Restore windows and tabs」を選ぶと，開いているタブと休止中のタブは以前のsessionStorageを使う．通常終了時と次回の起動時の両方で復元を選んだ場合に限る．クラッシュとChromiumの再起動はTASK-307の判定に従う．プライベートとゲストは対象外である．

Archiveから⇧⌘Tで開き直したタブと，休止中のタブを複製した場合の複製先は空で始まる．

## TASK-312　開いているタブの複製

サイドバーのDuplicateは，元のタブにWebContentsがある場合に，その時点のsessionStorageを別の名前空間に複製する．複製後は元のタブを変更しても閉じても，複製先の値は変わらない．フォルダとSplitでは各タブに同じ条件を適用する．プライベートウィンドウではDuplicateを使えない．

Rustのduplicate_itemは元と先のタブIDの対応をSwiftに返す．WorkspaceAdapterは複製先を表示する前に，ARWindowHostを介してTabHistory::Duplicateを呼ぶ．同じプロファイルのWriterからWebContentsを取得し，ChromiumのCloneを呼ぶ．元の履歴を読み取れない場合も，画面で使っている一時的な名前空間を複製し，元のファイルは更新しない．

複製先の履歴には行のURLを1件だけ入れ，新しい名前空間のIDを保存する．次回起動時は休止中のほかのタブと同じ手順で復元する．複製直後に異常終了すると，書き込みが間に合わず複製先が空になる場合がある．名前空間のIDと値は同期しない．

## TASK-325　消去後に開いているタブを複製する場合

履歴を消去しても，開いているタブのsessionStorageは残る．複製先では複製時点の値を読める．元のタブのWriterは履歴の保存を停止したままにし，複製先には行のURLを1件だけ保存する．タブの削除で無効になったWriterは，その後に履歴を消去しても複製元に使わない．

| 操作 | Chromiumの消去対象 | sessionStorageの扱い |
|---|---|---|
| 履歴のURLを1件削除 | HistoryServiceのURL削除 | 残る |
| 履歴のみ，全期間または期間指定 | DATA_TYPE_HISTORY | 残る |
| キャッシュのみ，Cookieのみ | DATA_TYPE_CACHE，DATA_TYPE_COOKIES | 残る |
| サイトデータ，全期間または期間指定．履歴との同時消去を含む | DATA_TYPE_SITE_DATA | 対象のサイトでは期間にかかわらず消える |
| サイト設定からドメインを指定して消去 | DATA_TYPE_DOM_STORAGEを含むドメイン指定の消去 | 対象のキーだけ消える |
| chrome://settings/content/allでサイトごとに消去，または表示中のサイトをすべて消去 | BrowsingDataModelの非パーティションデータと指定したトップレベルサイトのパーティションデータ | 一覧の作成後に複製したタブでも対象のキーが消える．同じキーのlocalStorageも消える．拡張機能とchrome://のsessionStorageは一覧にも一括消去にも含めない |
| ページ情報からサイトデータを消去 | ページが記録したBrowsingDataModelの対象キー | 複製先を含む全名前空間から対象のキーが消える．同じキーのlocalStorageは，そのページでアクセスしていなくても消える |
| 履歴だけを消去した後に元のタブを閉じる | Araratのタブ履歴 | 開いている間は値を保持し，最後のハンドルを解放するとディスクから削除する |

元のChromeでも複製先に値が残り得る．設定画面のSiteSettingsHandlerはBuildFromDiskで一覧を作るが，components/browsing_data/content/browsing_data_model.ccのPopulateFromDiskはsessionStorageを取得しない．all_sites.tsの一括消去は表示中のグループごとにサイト別の消去を呼ぶ．一方，page_specific_site_data_dialog.ccが使う一覧にはページがアクセスした名前空間のIDが入る．StorageRemoverHelperはそのIDだけをDeleteSessionStorageに渡す．

Araratでは設定画面の一覧に，localStorageと同じHasStorageSchemeの判定を通るsessionStorageを含める．一覧では名前空間IDを空にして同じストレージキーを1項目にまとめる．使用量は取得できないため，従来どおり名前空間ごとにChromiumのkSmallAmountOfDataInBytesを加算する．

StorageRemoverHelperはsessionStorageのキーごとにStoragePartition::ClearDataをREMOVE_DATA_MASK_LOCAL_STORAGEで1回呼ぶ．呼び出すたびに消去時点の全名前空間を列挙し，キーが完全に一致したデータを消す．不透明なオリジンを渡すと全件が対象になるため，その場合は呼び出さない．

履歴を消去すると，ApplyInvalidationPolicyはareas_から対象を削除する前にSetShouldPersist(false)を呼ぶ．WebContentsがハンドルを保持する間は読み書きできる．閉じた後はSessionStorageImpl::DeleteNamespaceが削除を開始するため，次回起動時の掃除には依存しない．

Chromiumのchrome/browser/browsing_data/chrome_browsing_data_remover_constants.hとcontent/public/browser/browsing_data_remover.hでは，DATA_TYPE_SITE_DATAがDATA_TYPE_DOM_STORAGEを含み，後者がDATA_TYPE_LOCAL_STORAGEを含む．content/browser/browsing_data/browsing_data_remover_impl.ccはこのビットをREMOVE_DATA_MASK_LOCAL_STORAGEに変換する．content/browser/storage_partition_impl.ccのOnSessionStorageUsageInfoはストレージキーで絞り込み，更新日時は参照しない．

消去対象を列挙した後に名前空間を複製すると，新しい名前空間が削除対象から漏れる．このため，列挙開始からsessionStorageの消去完了までは，同じストレージパーティションで複製したタブのsessionStorageは空で始まる．ドメイン指定の消去中は対象外のサイトでも同じ制限がある．消去完了後に複製すると，消去対象のサイトでは消去後に書いた値だけを読める．

## 保存と復元

Chromeは chrome/browser/sessions/session_service_base.cc:290–317 で既定パーティションの名前空間を保持し，components/sessions/core/session_service_commands.cc:926–932,1233–1236 でIDを読み書きする．chrome/browser/sessions/session_restore.cc:1182–1188 がハンドルを再取得し，chrome/browser/ui/browser_tabrestore.cc:71–82 が SessionStorageNamespaceHandleMap を作ってWebContentsに渡す．

Araratは engine/patches/ararat/browser-window-factory.patch:26–27 で標準の復元を無効にしている．従来は独自の履歴から復元する際に名前空間の引数に nullptr を渡していた．

- engine/ararat/ararat_tab_history.mm:48–66 と engine/ararat/ararat_history_files.cc:200–210,278–286 は，選択中の履歴エントリの extended_info_map にIDを保存する．プロファイルとitem IDごとの既存ファイルを使うため，DB移行は不要で，IDはRustにも同期先にも渡らない．旧ファイルの履歴はそのまま読める．
- core/ararat-ffi/src/lib.rs の session_storage_rows と macos/Sources/Ararat/main.swift:12213–12221 は，対象のプロファイルで復元できるitem IDとURLを返す．Archive配下のタブは除く．削除が未完了でも，削除要求の後に戻したタブは復元対象に含める．engine/ararat/ararat_tab_history.mm はプロファイルを読み込むたびに全対象の履歴を同じキューで読み，収集完了後にだけ掃除を開始する．
- core/ararat-core/src/live.rs:245–264 と macos/Sources/AraratKit/EngineAdapter.swift:820,2245–2265 を経て，engine/ararat/ararat_window_host.mm:4944,5011–5015 が履歴とハンドルを渡す．engine/ararat/ararat_session_storage.h:22–57 はプロファイル，item ID，保存IDの一致と参照数を確認する．別のWebContentsが使っている場合，IDがない場合，重複や破損がある場合は空で開く．同ファイル:59–71 が削除と終了時の保持を扱う．WebContentsの置換は engine/ararat/ararat_window_host.mm:5260 と engine/ararat/ararat_tab_history.mm:341–346 で追跡する．
- core/ararat-core/src/edit.rs:1778,1849–1883 の削除要求は engine/ararat/ararat_tab_history.mm:131 でハンドルを解放する．Chromiumの ContentPlatformSpecificTabData に参照を残すと，閉じた後も領域が残る．Araratが管理するハンドルはその参照から外した．macos/Sources/Ararat/main.swift:2721–2747,2968 の再オープンでは元のIDを渡さない．

### TASK-314　履歴の読み取りとsessionStorageの掃除

従来は履歴を1件でも読み取れないとFiles::SessionIdsがnulloptを返し，HistoryWatcher::Watchがほかのタブの復元も見送っていた．TASK-314では，読めた分だけ復元し，全件を確認できたときだけ未使用の名前空間の掃除を開始するようにした．消去中に世代が変わった場合も掃除の可否は維持する．

休止中のタブも起動時の一覧に含め，後から開く際は個別にReadとAcquireを行う．プロファイルの破棄時にはUnloadがハンドルを保持対象にして解放し，再読み込み時にはOnProfileAddedからWatchを再実行する．Araratは--no-startup-windowで起動し，Chromiumの標準のセッション復元を無効にしている．ストレージサービスの再接続時には，すでに掃除を開始していた場合だけ再開する．

AraratSessionStorageTest.UnreadableHistoryは3回の起動で，読めるタブの復元，読めないタブと復元対象外の名前空間の保持，権限回復後の復元と掃除を確認する．

| 履歴の状態 | 履歴ファイルの扱い | sessionStorageの掃除 |
|---|---|---|
| 現世代で更新から90日以内，内容とURLが有効 | 復元に使う | 収集したIDを残す |
| ファイルがない，または内容が無効 | 復元に使わない | 続行する |
| 読み取れた履歴が旧世代，または先頭部分が欠落 | 削除を試み，残ってもLoadが復元を拒否する | 続行する |
| 更新から90日超 | 読み取り権限にかかわらず更新日時で判定して削除を試みる | 復元対象が残って読み取れない場合だけ見送る |
| 不正な名前，余分なディレクトリ | 削除を試みる | 削除できなくても続行する |
| 正しい名前で更新から90日以内のファイルを読み取れない | Pruneは残し，ほかのタブの保存と復元を続ける | 読み取れないタブが復元対象の場合だけ見送る |
| 世代を確定できない，履歴ディレクトリを列挙できない，または検索権限がない（0400，0000など） | 保存と復元を保留する | 見送る |

起動時にPruneが正しい名前で期限内のファイルの先頭44バイトを確認し，Loadが復元候補の内容を1回読む．Loadは開いたファイルの更新日時で期限を判定する．

### TASK-322，TASK-324　履歴を読み取れないタブを開く場合

履歴ファイルを読み取れなくても，親ディレクトリに書き込めればファイルを置換できる．世代を確定できない場合は，履歴がある全タブで読み取りに失敗し得る．いずれの場合もタブは行のURLで開く．SessionAreas::ForOpenはUnreadableのときだけ行のURLを記録し，読み取りに成功した場合とAbsentの場合に記録を消す．

| 操作 | dcb095274で通常の保存が成功した場合 | TASK-324での復元対象 |
|---|---|---|
| 読めないまま開き，同じURLで終了 | 今回の履歴とsessionStorage | 元の履歴とsessionStorage．今回の一時データは残らない |
| 別のURLに移動するか，リダイレクトされる | 移動後の履歴とsessionStorage．ピン留めのタブは行のURLが変わらないので，移動したまま終了するとどちらも残らない | Todayでは移動後の履歴とsessionStorage．ピン留め中は元の履歴とsessionStorage |
| 読めるようになってから開き直す | 復元後の変更 | 同左 |
| ファイルがないか，読み取れた内容が無効 | 今回の履歴とsessionStorage | 同左 |
| タブを閉じるか履歴を消去する | 消去対象の履歴は復元しない | 同左．消去前のWriterは移動後も保存しない |

Bindは読めないタブのWriterを一時的に停止する．Live::update_metadataが移動先を行に反映するのはTodayだけなので，Trackは確定したURLが行のURLと異なるときにcoreのis_in_todayを参照する．保護中にピン留めすると，移動しても保護を続ける．ピン留めを外すだけでは行のURLは変わらないため，次にメインフレームで行と異なるURLへの移動が確定すると保存を再開する．保存を再開した後にピン留めしても保護は戻らない．一時的な名前空間は永続化せず，保護を解除した時点で通常の保存対象にする．別のウィンドウに移動しても，SessionServiceBase::TabInsertedはAraratが管理する名前空間の設定を変更しない．元のファイルが無効だった場合や元のURLがすでに行と異なっていた場合，同じURLのまま終了しても次回は復元できない．

起動時に読めない項目があれば，未使用の名前空間の掃除を見送る．プロファイルの破棄が始まった場合は応答を破棄する．ApplyInvalidationPolicyはclear_epochの更新と同時にareas_から対象を削除する．SessionIdsの応答はWatch時のSessionAreasへのWeakPtrを使うため，消去後に同じプロファイルの領域を作り直しても古いIDを渡せない．

UnreadableHistoryはHistoryWatcherの起動からRead，Bind，Writer::Saveを経て，再起動後に戻る操作とsessionStorageを検査する．試験側でRestorableRowsとAraratProfileDeletionCommittedを定義し，WebContentsの復元にはNavigationControllerを使う．実際のウィンドウのopenURLとSwiftのコールバックは通らない．OrphanとRestartRestoresNavigationAndStorageAfterReadFailureはこの試験に統合した．ClearAfterUnreadableOpenDoesNotRestoreOldHistoryは消去後に移動するClearAfterUnreadableOpenに置き換えた．

## 消去とサービス再接続

タブを閉じたときやArchiveに移したとき，Files::Purgeは履歴ファイルを開く際にアクセスを拒否されると，ファイルの削除を試みてその結果を返す．保存時刻を確認できないため，消去要求の後に開き直したタブの履歴も，読み取り権限がなければ削除する．

coreのHistoryPurgeはタブ単位で，プロファイル全体の消去は再開できない．Files::Clearは世代ファイルの更新に失敗すると，プロファイルの親ディレクトリに空のファイル `Ararat Tab History Clear <プロファイルのディレクトリ名>` を作る．プロファイル内に書き込めない場合でも，このファイルが残っていれば，次回の起動時にEnsureが新しい世代を保存して印を削除するまで履歴の読み書きを止める．世代の更新後に残った旧世代の履歴は，次回の起動時にPruneが再び削除を試みる．

世代を更新できず，親ディレクトリにも書き込めず，履歴も削除できなかった場合は，次回の起動時に古い履歴が復元される可能性がある．設定画面から履歴を消去した場合，AraratClearBrowsingDataはCheckDeletionBarrierでタブ履歴の処理を待ち，失敗時には設定画面に「Some data could not be cleared.」と表示する．

このMacでArchiveに移すと，finish_listed_item は HistoryPurge を作り，戻る・進むの履歴ファイルとsessionStorageを削除対象にする．同期でArchiveへの移動を受信した場合も同じ範囲を削除する．以前は受信時にページだけを閉じていたため，開き直すと以前の履歴とsessionStorageが復元されていた．core/ararat-core/src/sync/store.rs の cleanup_item_state_after_merge はツリーの修復後に受信前と比較し，スペースの削除でArchiveに移った場合も受信と同じトランザクションで削除要求を保存する．プロファイル変更時は移動元だけを対象とする．

以下のChromiumの行番号は159にTASK-307を適用した時点のもの．

chrome/browser/profiles/profile_impl.cc:871–886,1342–1373 の起動時消去は，CookieとsessionStorageの読み込みが完了するまで未完了とする．components/services/storage/dom_storage/session_storage_impl.cc:706–758 では，DBを開いた時に初めて起動時消去を実行するためである．

content/browser/dom_storage/dom_storage_context_wrapper.cc:344–356 は，ストレージサービスに再接続すると生存中の名前空間を再登録する．復元対象を収集中なら掃除を保留し，収集済みなら再登録後に掃除する．同 session_storage_impl.cc:448–469 は登録されていない領域を回収する．

engine/ararat/ararat_privacy.mm:171–195 のサイトデータを含む閲覧データ消去と，engine/ararat/ararat_site_settings.mm:335–344 のドメイン別消去は content/browser/storage_partition_impl.cc:343–365,469–480,3171–3186 を通る．同 session_storage_impl.cc:291–358 は全名前空間を列挙する．一度ロードした名前空間で，メモリから領域だけを解放した場合は session_storage_namespace_impl.cc:125–162 で削除を省略していた．この場合もDBのメタデータから該当キーを削除するよう変更した．

## 親が実行する検証

- browser_tests の AraratSessionStorageTest.* と AraratNewSessionStorageTest.* はPRE段階を含めて実行する．ClearSiteとClearBrowsingDataは，最初の起動で2サイトに書き込み，次の起動でタブを表示する前に消去する．消去前後の名前空間と，休止解除後および再起動後のページから見える値を確認する．ClearSiteでは別ドメインの値が残る．TASK-307の AraratSessionCookiesTest.* と AraratNewWindowTest.* も再実行する．
- content_browsertests の *DOMStorageBrowserTest.ReconnectWhileCollectingTabs* は収集前後の再接続を確認する．components_unittests の *SessionStorageImplTest.ClearAfterUnloadingArea* はメモリ解放後の消去を確認する．
- history_files_unittests とSwiftのテストビルドを実行する．Araratの実際のウィンドウでの復元は，エンジン単体のテストでは確認できない．

Chromeの複製経路は chrome/browser/ui/browser_commands.cc:398，content/browser/web_contents/web_contents_impl.cc:4510–4524，content/browser/renderer_host/navigation_controller_impl.cc:3097–3115 にある．session_storage_impl.cc:174–181 の kImmediate は未ロードの複製元を空として扱う．
