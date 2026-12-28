# TASK-307　正常終了後のセッション Cookie

## 原因と変更

0.0.14 の更新検査で，P14q の正常終了後には keep だけが残った．一方，C2 と R2 では正常終了後も Default の DB に sess が残った．古い版は次の起動で残りを消す．Spotify のログインがこの種類の Cookie に依存するかは未確認である．

commit 6f794c620 は，ワークスペースの管理外の窓を Chromium が開くのを防ぐため，起動設定を DEFAULT に固定した．この固定（engine/ararat/ararat_window_host.mm:465-479）と Browser の復元対象外指定（engine/patches/ararat/browser-window-factory.patch:26-27）は維持する．窓は macos/Sources/AraratUI/LaunchPlan.swift:9-20 が復元する．macos/Sources/Ararat/main.swift:12207-12212 のコールバックで，すべての通常プロファイルが起動時と消去時に同じ設定を参照する．

## Chromium 159 の判定箇所

以下の行番号は session-cookies.patch の適用前である．

| ファイル | 判定 |
| --- | --- |
| chrome/browser/prefs/session_startup_pref.cc:200-202，chrome/browser/ui/startup/startup_browser_creator.cc:973-1035 | LAST と LAST_AND_URLS が復元対象．初回起動，再起動，ロック解除，ゲストとプライベートを補正する |
| chrome/browser/profiles/profile_impl.cc:1305-1340 | 通常プロファイルでは保存は常に有効．読み戻しはクラッシュまたは復元設定で有効．session storage の起動時消去にも同じ判定を使う．機能フラグは chrome/browser/ui/startup/features.cc:9-10 で既定有効．Ararat のタブに以前の sessionStorage の名前空間が再接続される保証はない |
| chrome/browser/net/profile_network_context_service.cc:1343-1344,1447-1456，chrome/browser/extensions/chrome_extension_cookies.cc:43-52 | プライベートはメモリのみ．通常のメインパーティションと拡張機能用の別 DB が保存・復元判定を使う．ほかのディスクパーティションはどちらも無効 |
| services/network/network_context.cc:3600,3905，net/extras/sqlite/sqlite_persistent_cookie_store.cc:856-857,899-918,1478-1481 | 読み戻さない起動で非永続行を削除し，取得対象からも除外する |
| chrome/browser/defaults.cc:11-12，chrome/browser/sessions/session_service_factory.cc:39-49，chrome/browser/sessions/session_data_service.cc:67-99,119-175 | macOS で最後の窓を閉じた時，終了処理中，強制保持時には消去を省く場合がある．前回未完了のサイト指定の消去は起動時にも処理する |
| chrome/browser/sessions/session_data_deleter.cc:134-150,184-194，services/network/cookie_manager.cc:77-86,192-209 | Restore windows and tabs でも終了時消去の指定は有効．Open a new window では通常のセッション Cookie も消去対象 |
| content/browser/storage_partition_impl.cc:1982-2019，services/network/cookie_manager.cc:211-234 | 遅延消去の対象は最終参照と更新の新しい方から7日を超えたセッション Cookie |
| chrome/browser/content_settings/host_content_settings_map_factory.cc:128，components/content_settings/core/browser/content_settings_pref.cc:450-474 | 保存済みの USER_SESSION と ONE_TIME は Chrome と同じ復元判定を使う．期限切れの判定は独立している |

「今回だけ許可」は chrome/browser/content_settings/one_time_permission_provider.cc:183-202 のメモリ上の value_map_ に入り，同一オリジンの最後のページを閉じると同ファイル:306-314 で失効する．components/content_settings/core/browser/content_settings_pref_provider.cc:275-295,301-349 は既存の永続設定を調整し，今回の許可を永続化しない．この経路の許可は Chrome と同じく再起動を越えない．

閲覧履歴だけの消去は Cookie を消さない．Cookie を含めた場合は engine/ararat/ararat_privacy.mm:155-185 が DATA_TYPE_SITE_DATA を渡す．プロファイル削除は engine/ararat/ararat_profile_deletion.mm:122,305-335,678 の既存処理を使う．消去した値を復元用に複製しない．

## 初回と再更新

通常プロファイルごとに同期しない pref ararat.session_data_ready を使い，起動時の値をそのプロファイルの存続中は固定する．新規の設定ストアでは直ちに true にする．既存で未設定なら false を書き，通常と拡張機能の両方の Cookie ストアの読み込み完了後に true を書く．正常終了後の初回は従来どおり消す．旧版のクラッシュ直後と適用済みのクラッシュ直後は Chromium の復元を維持する．明示的な false は移行の中断なので，クラッシュ後も消去を再試行する．SQLite の削除失敗はログだけで，読み込みコールバックには成否が渡らない（net/extras/sqlite/sqlite_persistent_cookie_store.cc:810-827,1478-1481）．ディスク障害時の消去成功までは判定できない．

旧版へ戻すと，旧版はこの pref を更新しない．true が残り，旧版の正常終了後にセッション Cookie が DB に残った場合，再更新で読み戻す経路がある．防止するには，旧版も毎回書き換えるプロファイルの終了記録と適用済み記録を対応付け，不一致なら初回扱いにする必要がある．今回の真偽値だけでは版の往復は識別できない．

## 検証

Chromium 159 で git apply --check を確認した．親の apply 後に patch-state.sha256 を更新し，series-check --release，browser_tests の AraratSessionCookiesTest.* と AraratNewWindowTest.*，settings-general を実行する．PRE_ を含む8ケース17段階は未実行である．

## VM での確認

1. ローカルサーバーでログイン時だけ有効期限のない Cookie を発行し，別の確認ページでは受信の有無だけを表示する．
2. 旧版でログインして正常終了し，更新後の初回にログアウトを確認する．
3. Restore windows and tabs で通常プロファイル二つに再ログインし，⌘Q と再起動後に両方のログイン継続と窓数を確認する．
4. 終了時消去のサイト，Cookie を含めて閲覧データを消去したプロファイル，プライベートで再起動後にログアウトを確認する．
5. Open a new window に変更し，再ログインと⌘Q の後に同じ確認ページでログアウトを確認する．
