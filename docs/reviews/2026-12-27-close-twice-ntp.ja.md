# 閉じる確認中の ⌘W と Chromium の新しいタブのページ

## TASK-278

Today の A，B を順に選んで B を閉じると，core は Chromium の返事より先に A を選択する．この間にもう一度選択中のタブを閉じると，B の確認で「残る」を選んでも，A は Archive に残る．この順序を `Live::archive` と `Live::cancel_close` で再現した．

`ARWindowHost` の閉じる処理のうち，開始時に `NeedToFireBeforeUnload()` が真で，まだ `BeforeUnloadFired` が届いていないものがあれば，その窓の `closeSelected()` を受け取って終了する．キャンセルまたはタブの削除で閉じる処理も一覧から外れる．通常の unload だけを待つタブは対象外で，TASK-196 の時間切れの判定は Chromium に任せる．

エンジンの再ビルド後に VM の `screen-today` で，確認中の再入力で隣の選択が残ること，「残る」の後で再び確認が出ること，両方の行が残ることを確認する．

## TASK-280

`UntrustedSource` は Google bar の iframe への応答を保留し，`OneGoogleBarService::Refresh` を呼ぶ．ungoogled の `block-requests.patch` で `OneGoogleBarLoaderImpl::Load` が応答せずに戻るため，遅延描画の完了後も読み込みが続く．Ararat のパッチを重ねて，通信を開始せずに `TRANSIENT_ERROR` と `std::nullopt` を返す．これでサービスが監視先に通知し，iframe に空の HTML が返る．取得処理を抜き出して通信先をスタブにした試験では，2 回の呼び出しへの失敗応答は修正前の 0 回から 2 回になり，通信の開始はどちらも 0 回だった．VM の `urlfield` と `screen-urlfield` で遅延描画と読み込みの両方の完了を確認する．

同じパッチのほかの変更も調べた．次の 3 か所はこのページの読み込みとは別の経路で，変更していない．Ararat での発生条件と利用者への影響は未確認である．

- `HashAffiliationFetcher::StartRequest` がコールバックを破棄する．`AffiliationFetcherManager::Fetch` はその応答に後始末も登録している．取得処理をリストに追加するのは呼び出しの後なので，同期的に応答を返すと後始末が先に実行される．
- `NtpBackgroundService::FetchCollectionInfo` が通知せずに戻る．カスタマイズ用のサイドパネルは `OnCollectionInfoAvailable` まで背景一覧の応答を保留する．
- `SpellcheckHunspellDictionary::DownloadDictionary` が失敗を通知せずに戻る．辞書がない場合にダウンロードへ進むと，初期化完了の通知も通らない．

翻訳モデルは呼び出し元が `false` を処理する．プロファイルのリセットは取得処理がない場合も続行し，DevTools の CSS データは解決済みの Promise を返す．コンポーネントの更新確認は既存の `restore-component-updater.patch` で復元済みである．

## TASK-279

Chromium はデスクトップで `showCustomizeButton` を常に有効にする．Ararat の窓にはボタンが開くサイドパネルがないため，新しいタブのページに渡すこの値を無効にした．表示条件の単独試験では真から偽に変わった．VM の `urlfield` と `screen-urlfield` は遅延描画後の `ntp-app` の Shadow DOM に `ntp-customize-buttons` がないことを確認し，続いてサイドパネルの URL を直接開く既存の検査も行う．
