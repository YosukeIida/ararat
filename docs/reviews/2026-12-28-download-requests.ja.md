# ダウンロード時の外向き通信の実測（TASK-285）

公開版 v0.0.14 では，ダウンロードの情報を Google Safe Browsing に送る要求は 0 件だった．同じ操作で，変更前の v0.0.12 は `sb-ssl.google.com` への照会を 3 件開始した．一方，v0.0.14 では dmg と pkg が保存の確認待ちになる．v0.0.12 では確認なしで保存されていた．

## 方法

使い捨ての VM（macOS 27.2.1）で，GitHub の公開版を使った．zip の SHA-256 は GitHub の digest と一致し，`codesign --verify --deep --strict` と `spctl`（Notarized Developer ID）は両方の版で成功した．

VM 内の HTTP サーバー（`127.0.0.1:8099`）から，無害な中身の `fake.dmg`，`fake.pkg`，`fake-app.zip`（app 入り），`plain.pdf`，`plain.txt` を取得した．記録は Chromium の `--log-net-log`（`IncludeSensitive`）と，VM の全プロセスのパケット（`tcpdump -i pktap,en0`）である．プロファイルは毎回新しく作り，`--use-mock-keychain` を付けた．

VM では名前解決はできるが，外への TCP 接続は拒否された（`ERR_CONNECTION_REFUSED`）．したがって，以下は要求の開始の有無であり，サーバーの応答は見ていない．

## Safe Browsing への要求

| 版と操作 | dmg | pkg | zip | pdf，txt | 設計の表のほかの送信先 |
|---|---|---|---|---|---|
| v0.0.12，ほかのアプリから URL を開く | 1 | 1 | 1 | 0 | 0 |
| v0.0.14，同じ操作 | 0 | 0 | 0 | 0 | 0 |
| v0.0.14，ページのリンクをクリックし，dmg と pkg は Keep も押す | 0 | 0 | 0 | 0 | 0 |

- v0.0.12 の 3 件は `POST https://sb-ssl.google.com/safebrowsing/clientreport/download?key=dummytoken` で，各ファイルの取得と同じ時刻に始まった．この記録の方法は照会を捉えられる．
- v0.0.14 の 2 つの NetLog には，`safebrowsing` と `sb-ssl` の文字列が 1 つも無い．パケットの記録でも，Ararat のプロセスはこれらの名前を解決していない．
- v0.0.14 の 1 回目の NetLog は末尾が閉じておらず，起動から約 2 分半より後を含まない．ダウンロードはその前に終わっている．約 6 分の全体はパケットの記録で確認した．2 回目（約 2 分半）は正常に閉じた．v0.0.12 のパケットは，記録の設定の誤りで取れていない．

## ダウンロードの完了と隔離

| ファイル | v0.0.12 | v0.0.14 | v0.0.14 の `com.apple.quarantine` | `spctl` の判定 |
|---|---|---|---|---|
| dmg，pkg | 確認なしで完了 | **Keep を押すまで未完了** | あり | rejected（no usable signature） |
| zip | 完了 | 完了 | あり．展開した app にも付く | app は rejected |
| pdf，txt | 完了 | 完了 | あり | 対象外 |

完了したファイルの中身は元と一致した．署名の無い dmg，pkg，app はどれも拒否の判定なので，Finder で開くと macOS が止める状態である．Finder で開く操作そのものは行っていない．

確認待ちの間，サイドバーの Library は「Download failed or blocked」，一覧の行は Keep と Discard のアイコンになる．理由の文は出ない．ファイルは `Unconfirmed <番号>.crdownload` として残る．

原因は Safe Browsing の無効化にある．Chromium は dmg と pkg を `ALLOW_ON_USER_GESTURE` に分類する．有効な時は `DownloadTargetDeterminer` が判定を照会に任せ，危険と判定されなければ確認を出さない．無効な時は端末内の規則に進み，アドレス欄から開いた時と，前日までに訪れたサイトでクリックした時のほかは確認を出す．初めて訪れたサイトの dmg では，クリックしても確認が出る．最後の文はリンクのクリックで実測し，アドレス欄と訪問済みのサイトの場合はソースから判断した．

## ほかの外向きの要求

Ararat のプロセスが開始した物は次で全部である．

| 送信先 | 時期 | 理由 |
|---|---|---|
| `update.googleapis.com/service/update2/json`（https，失敗後に http） | 起動直後と約 2 分後 | コンポーネントの更新の確認（注釈 `update_client`）．v0.0.12 でも起動直後に出る |
| `www.google.com`（接続だけ．HTTP の要求は無い） | ページを開いた時，ダウンロードの時，その後の約 30 秒ごと | 事前接続（NetLog の `is_preconnect`）．既定の検索エンジンへの `SearchEnginePreconnector` と推定する．v0.0.12 でも出る．ファイルの URL や名前は渡らないが，ダウンロードと同じ時刻に接続が起きる |
| `github.com` | 更新の確認の案内で「Check Automatically」を押した時 | Ararat の更新の確認（Sparkle）．押すまでは出ない |

### macOS の Safe Browsing

VM のパケットには `safebrowsing.googleapis.com` の名前解決もあるが，出したのは Ararat ではなく macOS の `com.apple.Safari.SafeBrowsing.Service` である．ログの理由は一覧の更新（`Google databases are empty or stale`）だった．

これとは別に，隔離の属性を付ける時，macOS のフレームワークが Ararat のプロセスの中で，ダウンロードの URL を**端末内の**一覧と照合する（`com.apple.syspolicy.downloads`）．Ararat を使わず，`osascript` で参照元の URL を含む隔離の属性を付けても，同じ照合が出た．照合の時に `safebrowsing.g.aaplimg.com`（Apple）の名前解決が 1 回出たが，ログでは端末の識別トークンの要求である．

VM の一覧は空で，照合は毎回「一致なし」だった．一覧と一致した時に，macOS がハッシュの一部などを外へ問い合わせるかは確認していない．案内の対象は Ararat が送る情報なので，この動作で案内が誤りになることはない．

## 残る点

- 応答のある回線では，コンポーネントの更新の後などに，別の要求が続く可能性がある．
- 測ったのは起動から約 6 分までである．それより後に始まる定期の通信は見ていない．
- v0.0.13 そのものは測っていない．

## ファイル種別の確認を出す条件（TASK-302）

- v0.0.12（Chromium 158）の `chrome_download_manager_delegate.cc:2111–2114` では，`CheckClientDownloadDone` が `SAFE` と `UNKNOWN` で `if (DownloadItemModel(item).GetDangerLevel() == DownloadFileType::DANGEROUS)` の場合だけ警告を復元する．dmg と pkg は該当しない．VM では接続が拒否されたため，サーバーが安全と回答したとは言えない．
- 修正前（Chromium 159）の `download_target_determiner.cc:1420` では，`(download_->HasUserGesture() && visits == VISITED_REFERRER)` を要求する．キーなしでは `CheckDownloadUrl` が `NOT_DANGEROUS` を返すため，初訪問のクリックでは同ファイルの 1071 行または 1093 行で `DANGEROUS_FILE` が残る．

Chromium 159.0.8154.113 の `download_file_types.asciipb`（版 70）で，macOS 指定を共通指定に優先した．表はファイル種別の規則を示す．拡張機能のインストールなどに固有の制限は別に適用される．

| 分類 | dmg，pkg 以外の拡張子 |
|---|---|
| `ALLOW_ON_USER_GESTURE`（ほかに 65 種） | action，applescript，as，atloc，bash，caction，cdr，class，command，configprofile，cpgz，crx，csh，dart，dc42，definition，diskcopy42，dmgpart，dvdr，dylib，efi，fileloc，ftploc，img，imgpart，inetloc，internetconnect，jar，jnlp，ksh，mobileconfig，mpkg，ndif，networkconnect，osas，osax，oxt，pax，pl，py，pyc，pyd，pyo，pyw，pyz，pyzw，rb，scpt，scptd，seplugin，service，sh，shar，smi，sparsebundle，sparseimage，spl，swf，tcsh，toast，udif，webloc，wflow，workflow，xip |
| `DANGEROUS` | macOS では該当なし |

`download-user-gesture.patch` は，ダウンロード制限のポリシーがない場合，初訪問でも操作があれば `ALLOW_ON_USER_GESTURE` を許可する．操作がなければ訪問済みでも確認を出す．アドレス入力は通常のタブと Little Window で `PAGE_TRANSITION_FROM_ADDRESS_BAR` を付ける．保存先を指定するメニュー，企業の制限，`DANGEROUS`，隔離属性，Safe Browsing の通信条件は変更しない．

`DownloadTargetDeterminerTest.VisitedReferrer` は初訪問のクリックと訪問済みの自動取得を検査する `UserGestureOnFirstVisit` に変更した．判定式だけの6ケースでは修正前に初訪問のクリックが失敗し，修正後は全件が通った．エンジンと Swift の試験，修正後の通信と隔離属性の実測は未実施である．
