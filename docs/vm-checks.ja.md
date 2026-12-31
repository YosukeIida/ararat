# VMチェックのローカルネットワーク権限

テストVMでは，Araratのローカルネットワーク確認ダイアログにVMランナーが「許可しない」と回答する．
ブラウザのテストフィクスチャはループバックとdata URLを使う．
バンドルIDと署名証明書が同じでも，実行ファイルが変わるとmacOSが再度確認することがある．

## テスト用ベースイメージの初回設定

1. ホストで `bash macos/scripts/build-vm-local-network-helper.sh OUTPUT_DIR -` を実行し，アドホック署名付きのヘルパーをビルドする．
   バンドルをゲストにコピーし，`ararat-test-sign` で再署名してから `/Applications/Ararat VM Local Network Setup.app` に配置する．
   ゲートはヘルパーのバンドルIDと署名証明書を照合する．
   新しいベースイメージで `ararat-test-sign` 証明書を作り直した場合は，`macos/scripts/vm-local-network-setup.sh` に固定したリーフ証明書のハッシュを更新する．
2. ゲストのVNCコンソールで通常のテストユーザーとしてログインする．
   「システム設定」→「プライバシーとセキュリティ」→「アクセシビリティ」で，**＋** からヘルパーを追加し，スイッチをオンにする．
3. 「システム設定」→「プライバシーとセキュリティ」の「アクセシビリティ」と「画面収録とシステムオーディオ録音」の両方で，ホストで`ARARAT_SIGNING_IDENTITY`にDeveloper ID Applicationの署名IDを設定してビルドした開発用バンドル（`net.iodine2.ararat`）を追加し，スイッチをオンにする．HIDのイベントを送る検査には，アクセシビリティの許可が必要である．
   どちらかの一覧に別の署名の`net.iodine2.ararat`が既にあるときは，先にゲストで`sudo tccutil reset Accessibility net.iodine2.ararat`と`sudo tccutil reset ScreenCapture net.iodine2.ararat`を実行する．一覧にあるbundle IDを**＋**で追加し直しても，古い署名の要件が残り，検査は`CGPreflightPostEventAccess`と画面の取り込みで失敗する．
   許可はチームのdesignated requirementに結び付くため，以後のDeveloper IDのビルドでも保たれる．
   再署名するとprovisioning profileが許可するentitlementが外れるため，ゲストはバンドルを再署名せず，ランナーはad-hoc署名のバンドルを受け付けない．
   `vm-run-in-console.sh` から起動したランナーの画面収録には，この許可が必要である．
   設定済みのゲストディスクを保存し，以後のテストでも `ararat-test-sign` の署名IDを維持する．
4. テストユーザーの画面ロックを無効にする．ベースゲストで `vm-local-network-setup.sh` を `vm-run-in-console.sh` と同じディレクトリに置き，`lume` として `bash vm-local-network-setup.sh --prepare-console` を実行する．
   コマンドはスクリーンセーバーを無効にし，スクリーンセーバーと画面ロックがともに無効であることを確認する．
5. `lume`がパスワードなしで時刻を設定できるようにする．`lume ALL=(root) NOPASSWD: /bin/date`を書いた`/etc/sudoers.d/ararat-date`を，モード0440で置く．クローンはベースを停止したときの時刻で起動し，`vm-unit.sh start`がスイートの実行前にホストの時刻に合わせる．
6. agentがゲストのアプリをアクセシビリティ経由で操作できるように，Cua Driverを入れる．ゲストはインターネットに接続できないため，ホストの`cua-driver`のcaskからアプリを写す．ホストで共有ディレクトリにzipを作り，それを付けてベースを起動する．

   ```sh
   ditto -c -k --keepParent "$(brew --prefix)/Caskroom/cua-driver/VERSION/cua-driver-rs-VERSION-darwin-arm64/CuaDriver.app" SHARE/CuaDriver.zip
   lume run ararat-base --storage "$ARARAT_VM_STORAGE" --no-display --shared-dir SHARE:ro
   ```

   ゲストで`lume`として，テレメトリを無効にして入れ，許可の画面を開く．

   ```sh
   ditto -x -k "/Volumes/My Shared Files/SHARE_NAME/CuaDriver.zip" /tmp/cua
   ditto /tmp/cua/CuaDriver.app /Applications/CuaDriver.app && rm -rf /tmp/cua
   xattr -dr com.apple.quarantine /Applications/CuaDriver.app
   mkdir -p ~/.local/bin ~/.cua-driver
   ln -sf /Applications/CuaDriver.app/Contents/MacOS/cua-driver ~/.local/bin/cua-driver
   printf '{"telemetry_enabled": false}\n' > ~/.cua-driver/config.json
   caffeinate -u -t 2; open -a /Applications/CuaDriver.app --args permissions grant
   ```

   ホストからゲストのVNCコンソールを通して許可を付ける．`lume ls`で得た値を`CUA_VNC_SERVER=127.0.0.1:PORT`と`CUA_VNC_PASSWORD`に設定し，`cua-driver permissions vnc shot FILE`と`cua-driver permissions vnc click X Y --label "許可する内容"`を使う．`--label`が無いとクリックは拒否される．「アクセシビリティ」は，案内に従って「システム設定」を開き，CuaDriverのスイッチをオンにして，ゲストのパスワードを入力する．「画面収録とシステムオーディオ録音」にはCuaDriverが表示されないため，「+」から「Macintosh HD」→「アプリケーション」→「CuaDriver」をクリックでたどって追加し（パスを入力しても追加されない），「終了して再度開く」を押す．`cua-driver permissions status`で両方がオンであることを確かめる．

   クローンではログイン時に常駐の処理が起動しない．`cua-driver call`の前に`open -a /Applications/CuaDriver.app --args serve --dangerously-bypass-approvals`を実行する．要素のトークンはsessionに属するため，呼び出しのたびに同じ`session`を渡す．このフラグは常駐を`unrestricted`モードで起動し，使い捨てのゲストではパスワード，プライバシーの許可，Gatekeeperのダイアログにも入力できる．`--permission-mode unrestricted`だけでは起動しない．モードは`cua-driver status`で確かめる．ホストのCua Driverは`standard`モードのままにする．
7. ゲストの画面を1920×1080の等倍に保つ．チェックはこの画面を前提に窓の位置と大きさを測る．画面の事前確認は，等倍になるまで最長30秒待ち，それでも違えば失敗する．ゲストの画面は起動のたびに新しいUUIDになるため，macOSは毎回新しい画面として扱い，既定のモードを当てる．macOS 27.2.1の既定は960×540の2倍表示で，保存したモードは残らない．そこで，ログインのたびにモードを設定するLaunchAgentを置く．ホストで`swiftc -O -target arm64-apple-macos14.0 macos/scripts/vm-display-mode.swift -o SHARE/vm-display-mode`を実行して設定用のツールをコンパイルする．ゲストでは，これを`~/.local/bin/ararat-vm-display-mode`に置き，そのプログラム，`RunAtLoad`，出力先`/tmp/ararat-vm-display-mode.log`を書いた`~/Library/LaunchAgents/net.iodine2.ararat.vm-display-mode.plist`を作り，`sudo launchctl bootstrap gui/501 PLIST`で読み込む．macOSは「App Background Activity」の通知を，ベースで1回だけ出す．

## `ararat-base`の更新

`ararat-base`はメンテナンス時に限って起動する．クローンはベースと同じ`machineIdentifier`を使い，macOSのApple Account初期設定画面が再び表示されるのを防ぐ．ベースを含め，AraratのVMは同時に1台までとする．ベースを起動する前に実行中のテストを終える．

1. `ARARAT_VM_STORAGE`に，外付けAPFSボリューム上のLumeストレージの絶対パスを設定する（例 `/Volumes/PRO-G40/lume`）．`vm-unit.sh start`と同様に，`"$ARARAT_VM_STORAGE"/ararat-*/config.json`または`"$HOME"/.lume/ararat-*/config.json`に該当する各ファイルに対して`lsof -t`を実行する．起動途中も含め，Lumeの実行ロックを保持するプロセスがあればPIDが表示される．すべての確認で終了コードが1かつ出力が空であることを確かめてから，`lume run ararat-base --storage "$ARARAT_VM_STORAGE" --no-display`で起動する．
   macOSの更新にはインターネットへの接続が必要だが，ホストでCloudflare WARPが動いているあいだは，LumeのNATからは届かない．Internet SharingがVMのサブネットをWARPのトンネルへNATせず，WARPが変換されていない送信を拒否するためである．更新するときは，repoのdevshellで`macos/scripts/vm-base-online.sh [共有するディレクトリ]`を使ってベースを起動する．このスクリプトは，ゲストの通信をgvproxy（ユーザー権限で動くゲートウェイ）に通す．gvproxyの通信はホストのソケットなので，WARPを通る．ゲストのSSHは`127.0.0.1:2232`（`ARARAT_BASE_SSH_PORT`）に転送され，`lume ssh`は使えない．クローンはNATのままで，外部には接続しない．
2. ゲストでmacOSまたはテストに必要なソフトウェアを更新する．macOSを更新するときは，Appleのソフトウェアカタログから対象の版の`InstallAssistant.pkg`を取得し，それを置いたディレクトリを共有する．ゲストで`sudo installer -pkg InstallAssistant.pkg -target /`を実行し，展開されたアプリの`Contents/Resources/startosinstall --agreetolicense --nointeraction --forcequitapps --user lume --stdinpass`に標準入力から`lume`を渡す．ゲストは新しい版で再起動する．TCCの許可，`ararat-test-sign`の署名ID，ヘルパー，画面のLaunchAgentは残る．最初のクローン作成前とメンテナンス後に，ゲストの`/private/var/folders`に残るAraratの一時ディレクトリ，`~/ararat-favicons-*`，`~/results`の古いテスト結果を削除する．`/private/var/folders`内のシステムデータは保持する．
3. ホストの別のシェルから`lume stop ararat-base --storage "$ARARAT_VM_STORAGE"`を実行する．停止後に`machineIdentifier`をホストのdesignディレクトリに記録する．

   ```sh
   identity="$HOME/.local/share/ararat-dev/design/ararat-base-machine-identifier.json"
   mkdir -p "${identity%/*}"
   jq -e '.machineIdentifier | select(type == "string" and length > 0)' \
     "$ARARAT_VM_STORAGE/ararat-base/config.json" > "$identity.new" &&
     mv -- "$identity.new" "$identity"
   ```

## チェックの実行

`bundle-app.sh` は梱包だけで Swift をビルドしないため，先に `swift build -c release --package-path macos` を実行する．省略すると，前の版のまま署名まで通る．

ホストのシェルで`ARARAT_VM_STORAGE`をエクスポートし，`macos/scripts/vm-unit.sh start <unit>`を実行する．スクリプトは`$ARARAT_VM_STORAGE/.ararat-<unit>.vm-unit`にリースを作ってから，同じボリューム上に`ararat-base`のクローン`ararat-<unit>`を作成する．記録済みの識別子を設定し，`~/ararat-vm-share`を共有して起動する．`lume`のログイン後にディスプレイの事前確認を実行する．`start`が成功したら，`ARARAT_TEST_VM=ararat-<unit>`を指定してランナーを実行する．スイートは起動直後のクローンを使う．

事前確認を単独で実行する場合はVM名とストレージを指定する．`--`の後にホスト側のコマンドを渡すと，事前確認を通過した場合に実行する．

```sh
uv run --script macos/scripts/vm-display-preflight.py \
  --vm ararat-example --storage "$ARARAT_VM_STORAGE" -- /bin/zsh RUNNER [ARGS...]
```

事前確認は指定したVMの起動時刻を記録し，`lume`がアクティブなコンソールにログインしていることを確認する．署名済みヘルパーは，コンソールの準備前と一時ウィンドウが赤から青に切り替わった後に，アラートを確認する．ホストはフレームを取得するたびにVNCに接続し，両方の色を順に検出する．SSHが応答していても，画面が更新されなければスイートを中止する．ホストからの取得に画面収録の許可は必要ない．`--self-test`でゲストを使わずにフレームの判定と失敗時の報告を検証できる．

ランナーの`guest-u16matrix.sh`と`guest-exitchecks.sh`はこのrepoになく，`~/.local/share/ararat-dev/design/vm/`に置いている．各ランナーは，`vm-local-network-setup.sh`と同じディレクトリに配置した`vm-run-in-console.sh`を通してSSHから起動する．`osascript`や`open`をSSH配下で動かすと，`sshd-session`の画面アクセスを確認するダイアログが出ることがあるためである．ゲートがシステムのアラートで止まったときは，ゲストのコンソールでアラートを閉じてから再実行する．ヘルパーが実際のダイアログに応答した直後に，同じビルドでゲートを再実行する挙動は未確認である．

ゲートは署名を検証し，バンドルの`CFBundleVersion`からCLIを選ぶ．ベースイメージに導入済みの旧ヘルパー（バージョン1）はそのまま使える．後述の機能を使うには手順1に従ってバージョン2をビルドし，配置する．`16672b2b`からビルドしたバンドルはCLIがバージョン2，バンドル表記がバージョン1であるため，再ビルドが必要である．

コンソールランナーの待機上限は，どちらのヘルパーでも画面のアラート確認1回につき10秒，Local Networkプローブ1回につき60秒である．プローブの60秒は，起動とコンソール処理に20秒，ダイアログ探索に25秒，「許可しない」の後の消失確認に5秒，Araratの通常終了と強制終了に各5秒を見込んでいる．バージョン1の各段階の待機時間はヘルパー内の固定値であり，ダイアログの検出，探索期限の到達，またはブラウザの終了まで探索を続ける．バージョン2は起動後の4段階の待機時間を引数で受け取り，ゲートが対象UUIDに対応する拒否またはゲートウェイからのTCP応答を確認した時点で探索を終えられる．ゲートはどちらのヘルパーでもアラートと証拠を検証し，合格後に実行ファイルのUUIDの記録を作成する．

画面確認の10秒と起動等に割り当てた20秒は未計測の設定値である．次回のクローン実行時にバージョン2の`timeline`で両方の所要時間を確認する．

`vm-u16matrix.sh`はLocal Networkゲートを呼び出すたびに，ゲストのIPv4ゲートウェイがホストのブリッジに割り当てられていることを確認する．ホストのリスナーはそのアドレスの空きポートで待ち受け，`ARARAT_LOCAL_NETWORK_PROBE_PORT`でポート番号をゲストに渡す．リスナーはTCP接続を受け付けて切断し，ゲートまたはランナーが終了した時点で停止する．ゲート全体の待機上限はコンソールが130秒，SSHが140秒，リスナーが150秒である．Local Networkのアラートが出なければ，ゲートは捕捉したSYNに対応するSYN-ACKを通過の証拠に使える．待ち受けポートを使うため，閉じたポートからのRSTに依存せずにプローブを完了できる．手動実行でポートを指定しなければ，ゲストがエフェメラルポートの範囲から番号を無作為に選ぶ．

ゲートは失敗するとゲストに診断ディレクトリを残し，その絶対パスを出力する．診断には失敗までに進んだ段階の記録が含まれる．

- `metadata`にはゲストの起動時刻，ヘルパーのバンドル版と実行ファイルのSHA-256，ブラウザ実行ファイルのUUID，経路とプローブ先のポート，起動前のゲート記録と`nehelper`のUUIDキャッシュの状態を記録する．ゲート記録の状態は0が有効，1が未作成，2が無効である．キャッシュの一致はplist内にUUIDの文字列またはキーがあることを示す．
- `timeline`にはプローブ，コンソール，ログのマーカー，パケット取得，証拠判定の時刻を記録する．バージョン2はブラウザのPIDとヘルパー内部の各段階も記録する．`result`，`error`，`launch-error`にはヘルパーと起動処理の出力を記録する．
- `pre-alert-check/`と`alert-check/`にはプローブ前後の画面確認の結果，エラー，タイムラインを保存する．`log`と`log-error`にはシステムのライブログと標準エラー出力を保存する．キャプチャを開始した実行では`packets`に時刻付きのTCPパケットが入り，`capture-error`にはキャプチャの診断が入る．

ゲストで`ARARAT_LOCAL_NETWORK_DIAGNOSTICS_DIR`を指定すると，診断ファイルをランナーの結果ディレクトリにコピーできる．診断の転送を設定したホストランナーは，失敗時も出力先の`local-network/`と`exit/local-network/`に診断を回収する．手動実行では，出力に示されたゲストのディレクトリをクローンの破棄前に回収する．ホストで`bash macos/scripts/vm-local-network-setup.sh --self-test`を実行すると，両方のCLIのスタブ，探索を早期終了するための証拠の判定，時間切れの報告と失敗時の診断の書き出しを確認できる．

`~/.local/share/ararat-dev/design/`にあるホスト側の`vm-u16matrix.sh`は，`~/ararat-vm-share`を転送に使う．実行ごとに固有のIDを指定する．ランナーは結果を指定されたホスト側の出力先に展開する．転送や展開に失敗した場合も，`EXIT`トラップで`<unit>.stage-<run>.tar`，`<unit>.res-<run>.tar`，一時バンドル`.scratch/ararat-bundle.*`を削除する．トラップが動く前にランナーが停止すると，tarが共有フォルダに残ることがある．

結果の回収後に`macos/scripts/vm-unit.sh stop <unit>`を実行する．このコマンドはクローンを停止・削除し，共有フォルダに残った`<unit>.`で始まるファイルを削除する．複製・起動・テストに失敗した場合も同じコマンドを使う．`stop`が後片付けを終えてリースを削除すると，次のクローンを作成できる．ゲスト側の展開先と一時ファイルはゲストのディスクに置く．

ゲートは通過条件を確認した主実行ファイルのUUIDごとに，ゲストユーザーの`~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/`に記録を保存する．この場所は`nehelper`のUUIDキャッシュと同じゲストディスクにあり，クリーンイメージからゲストを作り直すと両方が失われる．

記録の1行目にはUUID，2行目には通過の証拠が入る．ログから手動で復旧した記録では，3行目に `Source: /absolute/guest/path` の形式で保存済みログのゲスト内の絶対パスを書く．
パスの後ろには，空白を1つ挟んで括弧書きの注記を加えられる．復旧した記録を使う間は，指定したパスに読み取り可能なログファイルを置く．

ゲストで個別に確認するには，`lume` として `bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app` を実行する．

ゲストでAraratのローカルネットワーク設定を変更した場合は，`rm -rf ~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate` でゲートの記録を消去する．次回のチェックでは新しい証拠が必要になる．
LANへのアクセスを許可する場合は，Araratのスイッチを入れる．未回答の状態に戻すには，
ローカルネットワーク設定から該当するアプリの項目を削除する．
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

ブラウザの検査が時間切れになったら，`.out` の `frontmost_bundle_id` で前面のアプリを確認する．
Little Windowとプロファイル削除の検査も，独自の待ち時間を超えて終了するときにこの情報を記録する．
プロファイル削除の検査では，スクリーンショットを撮る前に記録する．
Little Windowが時間切れの後も検査を続けた場合は，`details` 内の該当する
`<step>_timeout`，`external_after_click`，`external_after_key` のいずれかを確認する．
`other_windows` には，他プロセスが画面に表示しているウィンドウの所有者（`owner`）とレイヤー（`layer`）を手前から順に記録する．
所有者がUserNotificationCenterの場合だけ，ウィンドウ名（`title`）も記録する．
デスクトップ要素とPIDが不明なウィンドウは除く．取得できなかった値は `null` になる．
空の配列は，一覧を取得できたが該当するウィンドウがなかったことを示す．

撮影に失敗したら，検査の `.err` で `ararat-trace: capture` を検索する．失敗するたびに，撮影名と理由が1行に記録される．
例えば，`ararat-trace: capture name=settings-appearance-appearance failure=exit(1)` は，`screencapture` が終了コード1で終了したことを示す．

Araratは，`CheckWindowWait` が最初に時間切れを記録したときに，画面収録の許可を確認し，ゲストのメイン画面全体を撮影する．許可は要求しない．
ゲストの再起動前に，最終JSONの直下にある `timeout_screen` のパスからPNGをコピーする．他のアプリも写るため，画像は機密情報として扱う．
Little Windowの各手順を含め，同じ検査で再び時間切れになったときは最初の撮影結果を使う．従来の `screenshot` にはウィンドウの画像が残る．
撮影に失敗すると，`timeout_screen` は `null` になり，`timeout_screen_failure` に理由が入る．画面収録の許可がなければ `permission_denied`，撮影が2秒以内に終わらなければ `timeout` になる．
`screencapture` が終了コード0で終了してもファイルがなければ `missing_file`（ログでは `missingFile`），ファイルをPNGとして読み込めなければ `invalid_png`（ログでは `invalidPNG`）になる．

`c2-close-split` のフェーズ60で時間切れになったら，`shown_space_id` が `default` か，
`selected_item`，`active_item_id`，`expected_default_item_id` が一致するかを確認する．
`c2-close-selection-registered` と `c2-close-selection-resolved` でも同じ項目を確認する．
この検査はウィンドウが背面にあっても進む．`selected_item` だけが空なら，最初にDefaultから移った時点の選択を調べる．
ワークスペースに選択が反映される前に移ると，空の選択が記録され，Defaultに戻ったときも選択が空になる．

`quit-empty-other-profile` のフェーズ3で時間切れになったら，`selection_diagnostics.tabs` に
`expected_dialog_items` の2件と `close-split-a`，`close-split-b` があるか確認する．検査はこの4枚が開いてから再度終了する．
過去の結果で `after_stay.tabs` が3なら，`rows_before` と `rows_after` の `close-split-b` を比較する．
c1，c2ともに，`lifecycle_changed_at` が同じまま `Open` から `Unloaded` に変わっていれば，
2回目の終了時に分割の2枚目を開く処理が取り消された可能性がある．

検査がキーウィンドウ待ちのタイムアウトを報告したときは，macOSから取得できた別アプリのウィンドウ名と所有者を
`window_focus_at_failure` に記録する．Araratが前面にいればキーウィンドウの有無を記録する．
`post_event_access` は，macOSがHIDイベントの送信を許可しているかを示す．
HIDイベントを送信する直前に記録する．キーウィンドウ待ちが送信前にタイムアウトした場合も記録する．

### フルVMゲートの通過条件

フルVMゲートの通過には `0 missing` が必要であり，適用対象のチェックはすべて通過しなければならない．

ホイールチェックは，スプリングの位置を **presentation-layer approximation**（プレゼンテーションレイヤーによる近似）として報告する．
ウィンドウの `CADisplayLink` の時刻からリフレッシュ間隔を求め，Core Animationのプレゼンテーションレイヤーから位置を採取する．
メインスレッドが初回の枠を欠測した場合は，別スレッドで同じ画面の更新を観測した先行サンプルを最大2件使う．
初回の読み取りには，開始後1周期以内という条件に従来の0.5msの許容幅を適用する．
`onset_probe` の `slot` と `read` はスプリング開始からの秒数，`offset` はページ原点からの変位である．
観測用スレッドの最初の読み取りが次の更新時刻に間に合わなかった場合は `probe_missed_early_slot` を記録する．
検査はコミット直後に非公開の `CATransaction.currentState` を読み（architecture.ja.md の非公開 API の規則が検査のフラグの下でだけ認める読み取りである），最外層（`submit_outermost=true`）の場合だけ観測用スレッドの値を採用する．
入れ子（false）または不明（null）でメインスレッドが初回を欠測した場合は判定不能とする．最外層でも画面に表示されたことまでは確認できない．

W4 +catx では，design が起動前に `/usr/bin/log stream --signpost --style ndjson --predicate 'subsystem == "Ararat"'` を開始し，ケースごとに保存する．
`--ararat-trace-space-scroll` を付けたときだけ記録する `SpaceWheel` の `space-reply-matched` と `main-queue-after-submit` を，プロセスと切替番号で対応付ける．
時刻と合否は signpost だけを取る回（`+log`）で確認する．標本の採取で処理が一時停止し，計測区間の長さが変わる可能性がある．
別の回（`+sig`）で，ブラウザ検査の開始時に Ararat 本体を対象に `/usr/bin/sample "$pid" 8 1 -mayDie -file "$O/$n.stacks.txt"` を実行する．
メインスレッドの集計スタックは参考に限る．各時刻に実行した関数は特定できない．標準エラーの `start + marks[].t` はホスト時計の秒数である．
`space-reply-end` は completion を実行した後の snapshot 応答処理の末尾，`replay-end` は各入力の再生処理の末尾を示す．
`before-timers`，`before-sources`，`before-waiting-start`，`before-waiting-end`，`after-waiting` で時間がかかった区間を特定する．
wheel-motion の標本採取が有効な場合だけ，`before-waiting` と `exit` で，ホストで観測した Core Animation の実行順序を挟む 1999999 と 2000001 で状態を記録する．
実行順序は OS によって変わり得る．`transaction_open` が true から false に変われば，その間にトランザクションが閉じたと分かる．
記録の欠落，状態不明，開いたままの場合は送信時刻を確定できない．これらの記録は合否に使わない．

`--ararat-trace-space-scroll` を付けると，メインスレッドの各処理が戻るときに，`SpaceWheelWork` が `処理名 start=… end=…` の形式でホスト時計の秒数を記録する．
同じプロセスの `start + marks[].t` を使い，`before-timers` から `before-sources` までと，`space-reply-end` から次の `exit-1999999` までの各区間に重なる時間を求める．
切替前に始まった処理も含める．処理名が同じ場合も，親の区間から子の区間の和集合を引き，重複を除く．記録のない時間は未確定とする．経過時間には待ち時間も含まれる．

最初の区間を `before-timers-end` で分ける．`beforeTimers` の観測点は順に `Int.min` と `Int.max` である．
両者の間と，後者から `before-sources` までの時間を比較する．同じ order の観測点の順序や，どのタイマーやフレームワークが動いたかは確定できない．
時間を処理ごとに集計する前に，run loop の入れ子や記録の欠落を確認する．

検査の `replay`，`check-tick`，`check-timer`，`display-link` と，プレビューの `prepare`，`prebuild`，`attach`，`preview-layout` を比較する．
`show-space` から `show`，`sidebar-update`，`snapshot-update` を追う．`snapshot-deferred` は更新をキューに追加する時間，`snapshot-drain` は保留した更新を適用する時間である．
`sidebar-rows`，`sidebar-render`，`sidebar-layout`，`container-layout`，`refresh-look` は個別に確認する．
`settings-model` は SwiftUI のモデルを同期的に更新する時間だけを含む．`drawn_report_only` は presentation の判定と独立に扱う．
切替ごとに `check-timer` と `display-link` の件数を `samples[].source` と照合する．件数がずれた場合は，内訳を使う前に原因を確認する．

どちらの経路でも，読み取り時点でスプリング曲線から求めた変位が半画素以内なら，初動の判定には直後の枠の観測を要する．位置は実測値だけを使う．
ジャンプの上限は，採取したフレームの間隔に対するスプリングの予測変位から求める．各フレームの時刻には，1リフレッシュ周期分の誤差を許容する．
開始直後のリフレッシュ枠の位置が，スプリングのトランザクションを送る前に採取した位置と完全に一致し，スプリングの開始位置から0.5画素を超えて離れている場合，その枠は開始前として扱う．
この枠には切り替え前のフレームが表示されていると仮定する．切り替え先のspaceが静止した状態で1枠だけ表示されても，採取する位置は同じになる．
内容・位置・スプリングを1回のCore Animationコミットで確定するため（`0ec11afd`），チェックではこの曖昧さを許容する．
これを許容するのは最初の1枠までで，次の枠を採取して移動を確認する．
開始前のサンプルは，ジャンプと着地位置への単調な接近の判定から除く．
必要な枠を採取できず，ほかの条件に不合格がない場合は判定不能とする．判定不能のチェックは，1回のフルVMゲートにつき各ケース1回まで再実行する．2回続けて判定不能なら不合格とする．

`20547c77` の W4（`+log`）を VM で実行したところ，初動が判定不能だった切替は macOS 27.2.1 で12件中4件，26.4 で12件中1件だった．
27.2.1 で判定不能だった4件では，`space-reply-end` から `main-queue-after-submit` までに約19〜22 ms かかった．
26.4 で同じ条件，同じ順番の切替にかかった時間は約4〜8 ms だった．
27.2.1 の4件では，この区間の最初の18〜21 ms は次の印がない空白だった．
この空白のうち，`SpaceWheelWork` で計測した Ararat の処理は，重なった時間を1回だけ数えると各0.12 ms 未満だった．空白の原因は未確定である．
各 OS で各条件を1回ずつ実行した．この観測だけでは，空白が原因で判定不能になったかどうかは分からない．

ホイールトレースの `first_moving_slot_ms` は，スプリング開始から，開始時の移動条件を満たした最初のリフレッシュ枠までの時間をミリ秒で記録する．
その条件を通過しなければ `null` となる．この時間は報告専用とする．

ヒッチの疑いは，合否条件から外して `report_only_conditions.no_hitch` に記録する．
候補では68回の切り替えのうち2回，developでは60回のうち0回だった．
候補の2回とも，スプリング開始126〜153 ms後の連続するコールバックで，6 pt以上の予測変位に対してプレゼンテーションレイヤーの変位が約0.35 ptにとどまり，次のサンプルでは変位が大きくなった．
フルVMゲートで，どちらかのホイールケースの `no_hitch` が10試行中2回以上 `false` なら，別の作業単位を立てて調べる．

ScreenCaptureKitは報告専用であり，タイミングの計測時は `--ararat-wheel-skip-drawn-capture` で省略できる．

アニメーションでスペースを切り替えるときは，プレゼンテーションレイヤーの位置が動いたフレームの表示予定時刻を記録する．
後続のディスプレイリンクの時刻がその値に達すると，Araratは最新のウィンドウタイトルを問い合わせる．
コールバックが届かなくても，アニメーションの完了時や中断時に保留を解除する．
「視差効果を減らす」が有効な場合やスペースを直接選んだ場合はすぐに更新する．
ホイールトレースの`marks`で`title-deferred`と`title-refresh`を照合する．後者には`display-link`か`stopped`が残る．
どちらの記録からも実画面への表示は確認できない．

再生後の`window_title`は動きの合否と分けて確認する．空のスペース（`empty`がtrue）では，ホストの`NSWindow.title`を示す`native`と`space`を照合する．
WindowServerの名前（`server`）と，Windowメニューでそのウィンドウを対象とする項目（`menu`）も`native`と照合する．
名前を取得できない場合やメニューがない場合は`null`，該当項目がない場合は空配列となる．Mission Controlの表示はゲストで別に確認する．

模擬Touch ID（`screen-passwords-touch-id`）にはdev-checkエンジンが必要である．リリースエンジンでは `engine-inapplicable` と報告し，失敗件数から除外する．

試験用のVMは，lume 0.10以降で動かす．`vm-unit.sh`は，すべてのクローンを`--audio-device null-output`で起動する．ゲストには音声の出力装置があり，アプリはそこへ再生できるが，音はホストに届かない．lumeの既定の，ホストにつないだ音声装置では，ゲストのChromiumの音声サービスが`OutputController::RecreateStream_Open`で1分以上止まった．このため音のある動画の再生位置が進まず，音声付きのPiPとメディアカードの検査は時間切れになった．`null-output`では，`RecreateStream_Open`の最長は74ミリ秒であった（2026-12-11）．BlackHoleは入れず，ゲストの既定の出力も変えない．

## 再起動後の同期設定

ゲストのコンソールで次のコマンドを実行する．

```sh
"$HOME/Ararat.app/Contents/MacOS/Ararat" --ararat-check=relaunch-sync
```

検査用のプロファイルとワークスペースを一時ディレクトリに作り，アプリを終了する．
2回目の起動では同じデータベースを開き，設定画面の検索から **Settings › Sync** に移る．
検査は **Set up sync** の見出しを確認する．**Create a sync group** ボタンは有効で，幅と高さがともに正であることを確認する．ボタンは押さない．
終了コードが0で，出力のJSONの`check`が`relaunch-sync`，`setup`，`create`，`ok`がすべて`true`なら合格とする．

## プライベートウィンドウの起動

ゲストのコンソールで`--ararat-check=private-window`と`--ararat-screen=private-window`を別々に実行する．
毎回`--use-mock-keychain`を指定し，`--user-data-dir`と`--ararat-db`に新しい一時パスを使う．
`ok`が真で，`failed_conditions`が空であることを確認する．

2枚目のプライベートウィンドウがキーになると，検査は初期タブの取り込みを待たずにコマンドバーで`about:blank?private-sibling`を確定する．
`private_command_on_key`，`private_command_today_once`，`private_command_page_selected`を確認する．
TodayにこのURLが1件だけあり，サイドバーの選択と表示中のページがその行と一致すればよい．
検査が進まないときは，最後の`second private command page`のログにある`matches=`と`details.command_today_matches`を比べる．2以上なら行が重複している．

両モードを数回実行し，`details`で確定操作直後の`initial_tab_at_submission`とコマンドバーの送信処理直後の`initial_tab_at_dispatch`を比べる．
`store_ready_at_submission`が偽なら，コマンドバーは送信を保留し得る．送信時の記録がなければ，送信処理はまだ実行されていない．

- `no_tab`はホストが返したタブが0件，`unassigned`は唯一のタブに項目IDがないことを示す．この検査ではどちらも取り込み前に当たる．
- `adopted`は項目IDの割り当て後を示す．ホストを参照できない場合やタブが複数ある場合は`unknown`になる．
- `second_key_fallback`は，検査側からキーウィンドウへの切り替えを要求したかを示す．

合格しただけでは，取り込み前に送信したかは分からない．キー通知待ちで時間切れになったら，ログの`observer=`と`second_key=`を確認する．
コマンドバーが開かなかった場合は`details.submission_error`に理由が残る．

両モードで，窓1が窓2のタブの行を選ぶ直前に`details.first_key_before_selection=true`，`details.second_key_before_selection=false`であることを確認する．
phase 4の`window 1 key`で時間切れになると，この2項目に最後の観測値が残る．ホストを参照できなかった窓は`unknown`になる．
phase 5で止まったら，ログの`private-window sibling=`行にある`first_key`，`second_key`と選択直前の値を比べる．

Clearで最後のプライベートウィンドウを閉じてから，Chromiumがリンクを新しいプライベートウィンドウで開く．
`private_link_target`は，唯一のタブが元のURLとタイトル`ararat-otr-navigation`を保ち，Todayでその行が選択されていることを確認する．

## リンクPeek

準備済みのゲストコンソールから，新規の一時パスを `--user-data-dir` と `--ararat-db` に指定し，
`--use-mock-keychain` と `--ararat-screen=peek` を付けて起動する．
会議リンクは `--host-resolver-rules="MAP meet.google.com ~NOTFOUND"` を付けて外部への通信を防ぎ，
フォアグラウンドタブが要求したURLを検査する．ほかのHTTPページは `127.0.0.1` と `localhost` で配信する．
ダウンロード先にはChromiumプロファイル内の一時ディレクトリを使う．

C1と `--ararat-compositor=c2` でそれぞれ実行し，C1では分割ペイン，C2では単一ペインを確認する．
結果には `_blank`，Shift＋`_blank`，Enter，会議リンク，コンテキストメニュー，通常タブのリンク，
修飾キー付きのリンク，設定をオフにした状態での遷移を含む．リダイレクト，スクリプトによるクリックとポップアップ，
ダウンロード，`window.close()`，ブラウザのフルスクリーン内でのPeek，
Little Window内のShiftクリックも試す．最初のShiftクリックでは，Peek内の読み込みが完了し，入力欄が `mousedown` を受けてから文字を入力する．
昇格後は，同じライブページがタブストリップに1つあり，昇格したタブの入力欄にも `mousedown` が届くことを確認する．読み込み中の昇格も含めて，
元タブを閉じた後の昇格取り消し，フォームとスクロールの保持，元ページのフォーカス，
元タブのアーカイブ，通常とプライベートの履歴を確認する．元タブに戻ると，次のクリックの前に保持していたPeekにフォーカスが移ることを確認する．
Peekを開いたままウィンドウをリサイズし，
カード外側のベールをクリックしても元ページに入力が届かないことを確認する．浮動サイドバー，コマンドバー，FindがPeekの手前に来ることを検査する．
C1では，ベールが分割した両方のペインを覆うことも確認する．

`peek_accessibility`，`peek_accessibility_dismissed`，`fullscreen_peek_accessibility` は，VoiceOverと同じく `AXUIElement` でウィンドウを読む．Peekを開いている間，一覧にあるページはPeekのページだけである．
`accessibilityChildren()` の直接呼び出しでは代用できない．`accessibilityChildren()` のオーバーライドの中で `isAccessibilityHidden()` を呼ぶと，直接呼び出しではすべての子が返るのに，AppKitは別プロセスに `kAXErrorAttributeUnsupported` を返す．
C2ではPeekが無くてもワークスペースのページが一覧に入らないため，閉じた後のページはC1でだけ照合する．

C1とC2の両方で[Peekのページ要求](research/peek.ja.md#peek内のページからの要求)を1件ずつ検査する．
アプリが応答し続け，カードと案内の表示が表の結果に一致することを確かめる．
カメラとマイクの要求には仮想デバイスを使う．
どちらのコンポジターでも，Peekを開いたまま元タブにアラートが表示され，
Returnで応答した後に同じPeekをEscで閉じられることを確認する．結果は `source_alert_reachable_during_peek` に記録する．

リンクPeekの全項目を検査するには `--ararat-screen=peek` を使い，開くときのアニメーションだけを検査するには `--ararat-check=peek` を使う．

`peek` と `all` のスイートでは，新規の一時パスと `--use-mock-keychain` を指定し，
各コンポジターで `--ararat-check=peek` を2回実行する．対照の実行では，ゲストの
「視差効果を減らす」をオフにする．結果には `reduce_motion_source` が `"system"`，
`normal_motion_installs_open_animation` が `true` と記録される必要がある．
`--ararat-peek-reduce-motion` を付けた実行では，`reduce_motion_source` が `"override"`，
`reduce_motion_skips_open_animation` が `true` になる必要がある．このフラグを受け付けるのは，一時パスを検証する `--ararat-check=peek` のみである．
どちらも実際にPeekを開き，`animateOpen` から戻った直後にカードのレイヤー上の `peek.open` の有無を記録する．
レイヤーが接続されていない場合や，観測結果または必須の条件が欠けている場合は失敗とする．結果ファイルはコンポジターと実行条件ごとに分かれる．

`focus_waits` は各フォーカス待ちの開始時と終了時の状態を記録する．
`focus_at_timeout` は待機がタイムアウトした時点の状態を記録する．既定のスナップショットはキーウィンドウの有無を
`key_window`，AppKitのファーストレスポンダーのクラスを `first_responder`，対象タブの
ネイティブページビューかその子孫がファーストレスポンダーかを `renderer_view_focused` に記録する．
入力欄，Enter，`_blank`，同一サイト遷移の試験ページは，タイトルを介して `document_has_focus` と
`active_element_is_source` を個別に返す．描画後の試験ページのタイトルを確認してからクリックする．
`mouse_down_target` はDOMの `mousedown` を最後に受け取った要素を記録する．観測値を取得できない項目はJSONのnullとする．
Peekの `waitForFocus` では，対象ウィンドウが存在しないかキーにならないままタイムアウトすると，
共通の `window_focus_at_failure` と `post_event_access` を記録する．
検査がHIDのイベントを送った後は，どの手順で失敗しても結果に `post_event_access` を記録する．印刷検査は実際のキーウィンドウを `print_trace` に記録する．

タイムアウトした操作は `timeouts` の `milestone` で特定する．各件の `workspace` にはキーウィンドウの番号，各ウィンドウの表示状態，選択項目，タブのlive IDとURL，各ワークスペースで表示中のPeekのlive IDとURL，Peekの両設定が入る．`request_count` はその時点でサーバーに届いた要求の件数であり，トップレベルの `fixture_requests` の先頭からこの件数までが対象になる．後続の検査に進んだ場合も，それ以前のタイムアウトをたどれる．

`mouse_down_traces` は左右のクリックについてAppKitのヒット判定と実際の受信先を，`key_traces` はキー，修飾キー，応答先を記録する．サイドバー，元タブのアラート，印刷プレビューへのHID入力は `pointer_traces` にウィンドウ番号と画面座標を残す．試験ページはイベントハンドラーを設置して描画を終えてからタイトルで準備完了を知らせる．イベントのPOSTには元URL，イベント種別，対象要素，`isTrusted`，リンクのhrefとtarget属性，各修飾キー，ユーザーアクティベーションが入る．サーバーはこれらのPOSTとローカルの遷移先へのGETをHostヘッダーとともに到着順で記録する．

`settings_trace` は保存した両設定と，Chromiumが選択項目についてデリゲートから読み取った値を記録する．自動Peekの有効値にはピン留め状態も反映される．設定オフの検査はこの読み取りを確認してから入力する．`route_traces` には各リンク操作のイベントと通信が入る．`off-shift` ではShiftクリックの対象，GETの到着先，新規ワークスペースウィンドウのタブのURLを照合する．`menu_trace` にはメニューの項目一覧，矢印キーとReturnを送る直前の選択項目，Returnで確定した項目名が入る．明示的にPeekを開く検査は，元タブのコンテキストメニュー操作がルーターに届き，対象URLにGETが届き，同じURLのPeekが表示されることを確認する．

`blank_routes`，`same_site_route`，`meeting_routes` には，描画済みの元ページとクリックを受けたネイティブビュー，
試験ページのイベントPOST，元タブとアクティブタブ，新規のタブやウィンドウ，PeekのURLと初回描画の状態を記録する．ローカルの遷移先にはGETも記録する．オフラインの会議リンクでは，通常クリックとShiftクリックのそれぞれで，新しい前面タブが要求したURLを確認する．

`redirect_route` は，元ページの描画済みタイトルを待ってクリックする．ネイティブ側のクリック対象，
リンクへのクリックの `isTrusted`，href，ユーザーアクティベーション，および `/peek/redirect` と
`/peek/redirected` へのGETとHostヘッダーを記録する．`peek_states` には，Peekの表示有無，live ID，
可視URL，タイトル，初回描画の状態の変化を観測した時点で記録する．タイムアウトには，これらの観測に加え，
元タブ，アクティブタブ，元ビューの表示状態を含める．成功条件は，Peekが最終URLに到達して初回描画を完了し，
選択中の元タブとそのURLが維持され，タブ数が変わらないことである．302が即座に完了して中間URLが観測されない場合も判定できる．

`download_route` は元ページの描画を待ち，Shiftクリックを1回送る．
`fixture_requests` にはDOMでクリックを受けた要素，`isTrusted`，Shift，href，添付ファイルへのGETを記録する．
`mouse_down_traces` にはAppKitの受信先を記録する．PeekのURLが添付ファイルを指し，案内が非表示で，GETが保留中になった時点で応答を解放する．
添付ファイルへの遷移は初回描画の前にダウンロードへ転じることがあるため，解放条件に初回描画を含めない．
`peek_states` にはlive ID，URL，案内とGETの保留状態を記録する．解放後はダウンロード一覧への追加，空カードの終了，元タブの選択とURLの維持を確認する．
ダウンロードと空カードの終了を待つ間にタイムアウトした場合は，ダウンロード一覧のURLと表示中のPeekのlive ID・URLを記録する．

`print_trace` は親ウィンドウの新規子ウィンドウから，スキームが `chrome`，ホストが `print` のWeb領域を持つ印刷プレビューを特定する．
ナビゲーション直後はプレビューにフォーカスがあっても，Chromiumが最初の描画まで入力を破棄することがある．
検査は可視のプレビューに有効なボタンが現れ，プレビューの入力ルーターが `active=true`，`blocked=false`，`ignoring=false` になるまで待ってから，印刷の見出しにHIDクリックを1回送る．
ダイアログがキーになり，レンダラーかその子孫ビューがファーストレスポンダーになった時点で入力ルーターの条件を再確認する．
Escを1回送る直前に `print_trace.at_escape.input_router` に状態を記録する．制限時間内に入力ルーターがアクティブにならなければ検査は不合格となる．
クリック先とクリック後のフォーカス，新規ウィンドウのレンダラーが公開するアクセシビリティ要素の件数・ロール・URLを記録する．
Escの送出時とタイムアウト時には，親・ダイアログ・キーウィンドウの番号，ファーストレスポンダー，プレビューの可視性，モーダル状態，Peekのlive IDとタイトルを記録する．
モーダルの終了，`afterprint`，同じPeekの維持，親へのキー復帰は個別に判定する．レンダラーのアクセシビリティはプロセス終了まで有効なため，以降の検査のタイミングに影響する場合がある．

このEscに限り，検査は `NSApp.sendEvent` の同期呼び出しの直前と直後に `ararat-trace: peek-print-escape` を標準エラーに出力する．
`kind=keyDown code=53` と，送信先とキーウィンドウの番号を照合する．各ウィンドウのファーストレスポンダーについて，クラス名と，対象のレンダラーかその子孫ビューに該当するかを確認する．
`observed_print_host=true` は事前に確認したスキームとホストを示す．ログの出力時にアクセシビリティの問い合わせは追加しない．
2行の間にChromiumのフィルターログがあれば，出力順を確認できる．この順序だけでは，Chromiumが除外したキーも，ウィンドウとFrameSinkIdの対応も特定できない．

`popup_traces` には，通常タブとPeek内の `window.open` 検査を記録する．
どちらもクリックハンドラ登録後の描画を待ってからクリックする．
試験ページのタイトルを介して，`button#trigger` へのクリック，`isTrusted`，
ハンドラ開始時の `navigator.userActivation.isActive`，および `window.open` の戻り値が
nullかWindowProxyかを記録する．呼び出し中と例外も区別する．サーバーが受信した `GET /peek/popup` と，新規タブや
ポップアップのURL・タイトルも記録する．両検査とも，戻り値がWindowProxyであり，
ポップアップにopenerがあることを確認する．`button#trigger` がアクティベーションのある
信頼済みクリックを受けた後，新規ポップアップが生成されずにタイムアウトすると，
結果に `BLOCKED` を記録する．

`resize_trace` には，指定したウィンドウの矩形，リサイズ前後の各ビューの矩形とネイティブのヒット判定，
前後それぞれのクリックを受けたDOM要素を記録する．`mouse_down_traces` には，元ページの入力欄，リンク，
フルスクリーン，リサイズの各クリックについて，AppKitのヒット判定と実際の受信ビュー，
キーウィンドウ，フルスクリーンの遷移状態を記録する．フルスクリーンの切り替え後は，
ウィンドウの遷移完了通知を待ってからクリックを送る．読み込み中の昇格では，最初のクリックで昇格処理が始まった時点で「Open as Tab」ボタンをもう一度クリックし，
遷移先のライブタブとTodayに保存された行がそれぞれ1つであることを確認する．

C1の `inactive_pinned_split_click` には，ピン留めした分割の非アクティブなペインで
別サイトへのリンクを最初にクリックしたとき，Peekが開くかペイン内で遷移するかを記録する．
この結果はチェックの合否に含めない．

## スペース名の入力前に作成フォームの表示を確認する

macOS 27と26.4のVMでexitスイートの`screen-space-name+png`を実行する．
ゲスト側の引数は`--ararat-screen=space-name`である．
チェックは同じフォームを開いたまま4回撮影し，撮影後に`Research`と入力して送信する．

1. `screen-space-name+png.out`の最終行で`details.create_page_samples`を読む．
   フォームが開いたことを最初に確認した時点で`create-page`を撮影する．
   `showCreateSpace`から戻って0.1秒，0.5秒，2秒が経過した後に順に
   `create-page-100ms`，`create-page-500ms`，`create-page-2000ms`を撮影する．
   `start_s`と`end_s`は同じ起点から単調時計で計測した開始時刻と終了時刻を秒で示す．
   この区間には撮影後にビュー階層を書き出す時間も含む．
   `reentrant_ticks`は撮影中に再入して処理を見送った回数である．
2. 撮影に成功した各記録の`image`を`images`で引き，PNGと同名のJSONを照合する．
   PNGに「Create a Space」と空の「Name」欄が写り，Dockが消えているかを確認する．
   JSONでは`CreateSpaceView.hidden`がfalse，`SpaceDockView.hidden`がtrueかを確認する．
3. フォームが最初に写った区間を記録する．2秒後も以前のサイドバーが残る場合は，
   チェックの合否にかかわらず，PNGとJSON，実測時刻を添えて製品の不具合の可能性を報告する．

## 全スペースにLookを適用する前の確認

両方のmacOSで `screen-look+png` を実行する．`images.apply-confirmation_popover` で上書きの警告と両ボタンを確認する．編集画面の寸法は変わらない．確認を開くたびに，Cancelにキーボードフォーカスがあり，キーウィンドウになったポップオーバー内に両ボタンのマーカーが表示され，有効になっていることを確かめる．

検査はメニューからUse for All Spacesを3回開き，その都度マーカーの位置と寸法を取得する．1回目はCancel，3回目はUse for All Spacesの中央をCGEventでクリックする．2回目はEscapeを送る．CancelとEscapeの後は，すべての保存済みLookとspaceのジャーナル件数が変わらない．承認すると元のLookが各スペースに1回ずつ保存される．どの操作の後も確認の両マーカーが窓から外れ，Transparency，Grain，メニューのマーカーが再び有効になる．

外部プロセスからアクセシビリティを調べるときは，標準出力の次の各phaseの直前にあるJSON行から `look_ax_window` と `look_ax_pid` を読む．

| `ok=true` のphase | 次の操作までの最短時間 |
|---|---|
| `apply_confirmation_focus` | Cancelをクリックするまで5秒 |
| `apply_editor_restored` | Cancel後にメニューを開き直すまで3秒 |

待ち時間は各phaseの最初の出力から数える．途中でフォーカスが外れて戻っても，時間は数え直さない．両方のphaseと `apply_escape_input`，`apply_escape_no_write` を含む全条件がtrueであることを確認する．時間切れの場合は `menu_selection`，`probe.cancel_frame`，`probe.apply_frame`，`probe.cancel_has_focus`，`probe.editor_restored` と `images.timeout_popover` を照合する．

アプリ内から取得したアクセシビリティツリーは空になることがある．`ax_snapshots` とアクセシビリティフォーカスは診断用に記録し，合否には使わない．

外部からの確認には `screen-look+png+ax` を使う．Cua Driverの `accessibility` と `daemon_running` が両方ともtrueのときだけ，ランナーが外部から読み取る．読み取らずにアプリの検査に合格することもある．その場合，外部からの確認は未実施とする．

9zzzfでは，Cua Driverにポップオーバーの窓番号（`look_ax_window`）を渡すと `ax_window_unresolved` が返った．ポップオーバーは親窓の `AXPopover` として読める．各phaseで `list_windows` を使い，同じPIDでポップオーバーのほかに画面に出ている800 × 600の親窓を1つに特定する．同じセッションの `get_window_state` にその親窓の番号を渡す．

9zzzg（`ee8e3c93`）ではmacOS 27.2.1（親窓133）と26.4（親窓118）で次の結果を得た．番号はこの実行に限る．

- `look-ax-confirm.txt` には警告の見出し，本文，CancelとUse for All Spacesの `AXButton` があり，どちらも `press` に対応した．親窓のツリー全体で `AXButton` は17件だった．
- Cancel後の `look-ax-editor.txt` にはLook options，Transparency，Grainがあり，ツリー全体で `AXButton` は33件だった．

両方のJSONは `elements_complete=false` なので，記録にない要素の有無は判断できない．アクセシビリティフォーカスの実際の位置とVoiceOverの読み上げは未確認である．

## 回答した後のローカルネットワークの許可

bundleを`~/ararat-app/Ararat.app`に置き，ゲストで`lume`として次を実行する．

```sh
bash vm-run-in-console.sh 150 /bin/bash vm-local-network-prompt.sh ~/ararat-app/Ararat.app
```

ベースイメージには，このパスに対する「許可しない」の判定が保存されている．この検査は，通信を行うHelperをLaunchServicesに登録し，そのDNSの通信をmacOSの確認の対象にする．その後，Araratの起動と終了を12回続ける．macOSが許可をもう一度確認すると失敗する．起動中に主実行ファイルのハードリンクが作られた場合も失敗する．判定が保存されていないパスにアプリがあると，macOSが見なすことがあるためである．終了コード3は，止められた通信が無く，判定できなかったことを示す．

## スペースのスクロール方向を反転した後の設定画面

macOS 26.4と27のVMでexitスイートの`screen-settings-spaces+png`を実行する．
ゲストでの引数は`--ararat-screen=settings-spaces`．
このケースの`.err`で，フェーズ11に`reversed wheel landed`と
`flushed settings drawing`がこの順で記録されることを確かめる．
次のフェーズ12では，SpacesペインにReversedが選択された状態で
`capture spaces`が記録される．

`screen-settings-spaces+png.out`の最後のJSONで，`ok`と
`conditions`の`scroll_wheel_natural`，`scroll_write_reopen`，
`scroll_wheel_reversed`，`capture`がすべてtrueであることを確かめる．
`images.spaces`に対応する回収画像`*settings-spaces-spaces*.png`を開き，
Reversedが選択されていることを確かめる．
共通の撮影処理は保存したPNGを1回読み，読み取れない画像，末尾が欠けた画像，
アルファ値が255の画素が1つもない画像を失敗とする．
アルファチャンネルのない画像は不透明として扱う．

## 別プロファイルへのドロップ拒否

macOS 27と26.4のVMでexitスイートの`screen-dock+png`を実行する．
初回は点が見えるように，行の下端から6pt上をつかみ，対象セルの上端から3pt下へ運ぶ．
2回目と撮影を伴わない検査では，行とセルの中央を使う．

`screen-dock+png.out`の`details.refused`に撮影直前の値が残る．
合成入力の`point`（x，y）と対象セルの`frame`（x，y，幅，高さ）は，
サイドバー左上を原点に右と下を正とするpt単位の座標である．
`target`が`named`，`state`が`dot`，`inside`，`refused`，`not_allowed`がtrueで，
実測した`alpha`と0.35の差が0.001未満であることを確かめる．
最上位のセルとカーソルの値は検査終了時のものである．

`conditions`の`capture_refused`，`refused`，`escape`，`drop_duration`，`drop_refused`が
すべてtrueであることを確認する．`images.refused`の末尾の点を`images.cells`の同じ点と比べ，
複製に隠れず見えるか，薄く見えるかを記録する．窓の撮影にはカーソルが写らず，
記録した値から禁止バッジの外観は判断できない．`drop_duration`で確認できるのは設定時間だけである．

## 拡張機能のポップアップでページを保存する

`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID '^page-only-extension-popup$' matrix` を実行する．
フェーズ61では，通常タブのタイトルにある JSON が `hash="#popup"` と `popupResult.type="popup"` を示し，エラーがないことを確認する．
すべての通常タブが遷移と読み込みを終え，URLと空でないタイトルが保存内容と一致した時点で，比較の基準を記録する（`before`）．
その後，ポップアップを保存用のページに遷移させる．

フェーズ62では，ポップアップがキーウィンドウになり，ページの読み込みが終わるまで待つ．
フォーカスが移ると，`probe.js` が通常の probe タブのタイトルにある JSON を更新する．
このため，`before` から `before-save` までは，このタブの `kind.Tab.saved_title` の変更だけを許す．ほかの差があれば⌘Sを送る前に検査を失敗とする．
すべての通常タブのメタデータが再び保存内容と一致した時点で，比較の基準を更新し，⌘Sを送る．
`page-only-extension-popup.out` で `page_only_save`，`app_popup`，`rows_unchanged` がすべて真であることを確認する．

`page-only-extension-popup.err` で `ararat-trace: page-only-extension-popup` を探す．
`wait-baseline` では，作成結果が届いたかを示す `report_ready` と通常タブの `stored_matches_live` を確認する．
`before-save` は保存を待つ間も毎回，`before` との差を記録する．
フェーズ63の `after` と64の `after-cancel` は，送信直前の `before-save` を基準にタイトル全文を比較する．
この2回の判定では `window` と `last_selected` だけを除外し，`diff` には両方の差を残す．
`read=false` は保存行の取得失敗を示す．
比較に失敗すると，`popup_key`，`active`，`frontmost_bundle_id` も記録する．

## 「Allow」を選んだ後のサイト設定

macOS 27 で毎回新しいプロファイルを使い，`--ararat-check=site-controls` を5回実行する．
各回の `exit/site-controls.err` と結果を別々に保存する．
`--ararat-screen=site-controls` でも同じログが標準エラーに出る．
`ararat-trace: site-controls phase=` の行で，phase 10 の「Allow」
（`popover=chooseBegin` から `popover=chooseEnd` の `accepted=true` まで）と
phase 11 の「Reset」（`item=-1`）の間にポップオーバーが閉じていないかを確認する．
表示直後に `popover=show` が出る．`reset choice` 待ちで `popover=false` になり，
`chooseBegin item=-1` が出ていなければ，表示の確認で止まり「Reset」を実行していない．
検査はメニューを開かずに選択時の処理を直接呼ぶ．

`popover=performClose` は Ararat が明示的に閉じるよう求めた時点を示す．
`popoverShouldClose` は閉じることを許可し，`popoverWillClose` は閉じ始め，
`popoverDidClose` は完了を示す．強制的に閉じるときは許可を求めないことがある．
`reason=nil` は理由の指定がない場合に出る．標準の終了理由だけでは契機を特定できない．
キーウィンドウ（`keyWindow`）とイベントの対象（`eventWindow`）の番号を，
表示中のホスト（`hostWindow`）とポップオーバー（`popoverWindow`）の番号と照合する．
ビューがウィンドウから外れると `popoverWindow=nil` になる．
前面アプリのバンドル ID（`front`）を確認し，起動後の秒数（`t` と `eventTime`）を比較する．
`event` は AppKit の直近のイベント種別の rawValue で，1 は leftMouseDown，10 は keyDown を示す．
イベントは古い場合や取得できない場合があり，時刻だけでは因果関係を判断できない．

## URL 欄の下に並ぶ拡張機能のボタン2件

VM の exit 検査で `screen-ext-actions+png@windows,urlfield-one,urlfield-two` を実行する．
ゲストは新規プロファイルを使い，`X=$HOME/fixtures/test_extensions` として
`--ararat-screen=ext-actions` と `--load-extension=$X/windows,$X/urlfield-one,$X/urlfield-two` を渡す．

`screen-ext-actions+png.out` で `conditions.capture_grid_popup` が真であることを確認する．
`details.grid-popup` の `popup_pt` と `capture_pt` はポップアップと撮影範囲の画面座標を pt で示す．
`contained` と `painted` はともに真でなければならない．検査は PNG 内のポップアップの左半分で青緑，右半分で紫を上下2点ずつ照合する．
`images.grid-popup` が指す最後の画像で「Ararat extension popup」が読めることを確認する．
`images.site-controls-grid` では接続情報の末尾が省略され，「All Site Settings…」との間に 8 pt の余白があることを確認する．
Site controls の検査では `internal_footer` でこの間隔を確認する．

`screen-ext-actions+png.out` で `conditions.capture_two_overflow` と
`details.two-overflow.visible` がともに true であることを確認する．
`images.two-overflow` と同じ UUID の `ext-actions-two-overflow` の PNG と JSON を開く．
サイドバー幅が199 pt のとき，URL 欄の下にボタンが2件並ぶことを画像で確認する．
JSON のビュー階層と `details.two-overflow` を照合する．
`row_pt` と各タイルの `frame_pt` はサイドバー内の座標を pt で示す．
`tiles` の各要素には拡張機能の ID とそのタイルの座標が入る．
両タイルの高さは32 pt，幅は `expected_tile_width_pt`，間隔は8 pt で，幅と間隔の許容差は1 pt である．
幅240 pt で URL 欄内に3件並ぶ状態は `images.three-actions` で別に確認する．

## Historyの再試行中と成功後のバナー

macOS 27と26.4のVMで
`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID . exit 'screen-toasts+png'`
を実行する．ゲストの引数は`--ararat-screen=toasts`．検査では履歴の削除に失敗する状況を作り，
「Try Again」を押した後に2件の完了通知を保留する．

1. `toasts-banner-retrying`と`toasts-banner`のPNGと同名のJSONを比較する．
   再試行中の撮影前に，2件とも削除待ちで，同じプロファイルの両ウィンドウに警告が残ることを検査する．
   PNGには操作したウィンドウが写る．バナーには引き続き「Try Again」が表示される．
2. `toasts-retry-success`でバナーが消えたことを確認する．検査では2件とも成功を返し，
   削除待ちが0件になり，両ウィンドウでバナーが消えてから撮影する．
3. `screen-toasts+png.out`で`failed_conditions`が空であることを確認する．
   `conditions`の`capture_banner_retrying`，`retry_clears`，`capture_retry_success`はすべてtrueになる．

## Library の Downloads の行間隔とステータス

VM の exit スイートで `screen-downloads+png` を実行する．ゲストでの引数は
`--ararat-screen=downloads`．phase 14 で Default に戻ったあと，完了した 2 件を
Library で撮影する．Library を閉じてからプライベートウィンドウを開く．

`screen-downloads+png.out` で `conditions.capture_library_multirow` が true であることを確かめる．
`images.library-multirow` の PNG を開き，`complete-check.txt` と `resume-check.bin` が
写っていることを確認する．先に撮った `images.library` には実行中の 1 件が写る．

`page_row_deltas_pt` には，表示中の隣り合う行の原点の y 座標の差が，上から順に pt で入る．
2 行なら値は 1 つになる．値を記録し，合否の基準は設けない．

phase 141で2行を撮影したあと，完了した `resume-check.bin` の行で合成文
`1,023.9/1,024 MB, 23 hours left` の幅を測る．追加撮影の間だけステータス欄の文字列を
差し替え，直後に戻す．ボタンは完了時のままである．Chromiumが実際にこの文言を出すかは検査しない．

同じ出力の `synthetic_status` で，欄のフォントで測った全文幅 `text_width_pt` と
実際の欄幅 `field_width_pt` を比べる．全文幅にセルの余白は含まない．
欄に収まるときは追加撮影を省き，`unverified_fits` を記録する．

`overflows` がtrueで，`synthetic_status.phase` が `awaiting_visual_check` のときだけ
`images["library-status-synthetic"]` を開く．ステータスの先頭と末尾の間に省略記号があり，
ボタンと重ならずに1行に収まるかを目視する．画像がない場合，判別できない場合，
ほかのphaseの場合は中央省略を未確認とする．既存の合否判定には含めない．

## ダウンロードしたファイルの隔離属性

ゲストのコンソールで，検査用アプリの実行ファイルのパスを `app` に設定する．
実行のたびに新しいディレクトリを使う．

```sh
run=$(mktemp -d "$TMPDIR/ararat-downloads.XXXXXX") || exit 1
"$app" --ararat-check=private-downloads --use-mock-keychain \
  --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite"
```

通常ウィンドウとプライベートウィンドウで，ループバック上のサーバからテキストファイルと
`readme.txt` だけを含むZIPを保存する．検査ではZIPを開かず，保存したファイルの属性を読む．
`ok` が `true` で，`failed_conditions` が空であることを確認する．
`conditions` の末尾が `_quarantine` の4項目は，それぞれのファイルに
空でない `com.apple.quarantine` が付いていれば `true` になる．
属性を取得できなかった場合は `quarantine_errno` にエラー番号が入る．
ZIPの保存名は通常時が `regular-check.zip`，プライベート時が `private-check.zip` である．
ディスクイメージと実行ファイルは対象に含めない．

末尾が `_where_froms` の4項目もすべて `true` であることを確認する．
`com.apple.metadata:kMDItemWhereFroms` の検査結果は `where_froms` に記録される．
通常の `regular_txt` と `regular_zip` では `status: present` と `source_matches: true` を求める．
`source_matches` は `urls` の先頭が検査で指定したURLと一致するかを示す．2件目は参照元（ある場合）である．
プライベートの `private_txt` と `private_zip` では `status: absent`（`ENOATTR` のみ）を求める．
未検査，読み取り失敗（`read_error`），解析失敗（`invalid_plist`）はいずれも不合格とする．

## プロファイル削除

設計側のスクリプトにプロファイル削除用のランナーパッチを適用する．
使い捨てVMでこの検査だけを実行するには，
`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID . profiledelete` を使う．
フルVMゲートでは `full-exit-extras.txt` がこの検査を指定する．

`profiledelete` では，`verify` での再起動も含め，起動のたびに
`--disable-features=SystemNotifications,AsyncDns` を1つの引数として渡す．
引数を分けたり，機能の一覧を変えたりすると検査は起動しない．

`--ararat-check=profiledelete` はケースごとに新しい一時ディレクトリ
`ararat-profiledelete.*` を使う．Chromium未作成の登録を含む3つの合成プロファイルを用意する．
通常のケースでは，Settingsでの削除拒否，同名カードと確認シート，beforeunloadでの中止，
ダウンロード完了待ちと待機の中止，対象ウィンドウの終了を検査する．検索，外部リンク，
Arcのデータのみの取り込み，再起動で削除済みIDが復活しないことを確かめる．
残存側のCookie・パスワード・拡張機能と保存済みダウンロードも照合する．
混在ウィンドウでは，対象ページのループバックGETを待ち，そのタブのlive IDが通常のDefaultブラウザに属することを確認する．
通常のケースではダウンロードリンクをクリックし，ページが受け取ったクリックの `isTrusted` とダウンロード要求を照合する．
検索語はコマンドバーに入力し，外部URLはLaunch Services経由で開く．Arcの取り込みではNot Nowを押して結果の表示を待つ．

別の5ケースでは，削除意図の保存後，Chromiumのウィンドウ終了と履歴書き込みの完了後，
Chromiumの登録解除後，ディレクトリの削除直後（Local Stateに記録する前），workspaceでの削除確定後にそれぞれSIGKILLで停止する．
ランナーは停止地点と終了ステータスを確かめたうえで，同じフィクスチャを再起動する．
再起動ごとにworkspaceとChromiumの登録，ディレクトリの消去を照合する．

各起動の結果とトレースは `exit/` に保存する．条件不成立や各手順のタイムアウト時には，
結果にケース名，停止した手順，Settingsとシートの `snapshot.markers` を記録する．
各マーカーには枠，実効の有効状態，対応する文言があればその文言が入る．
マーカーが見つからなければ `null` を記録する．撮影に成功した場合，ランナーは
ケースごとのスクリーンショットとビュー階層も同じディレクトリに保存する．
トレースにはクリック位置のビューまたはキー入力の受け手と，各待機条件の成立を記録する．
スナップショットにはループバック要求，ブラウザとタブのID，最後の入力，コマンドバーと取り込みの状態も残る．

## パスワードの詳細と未保存の変更

開発用の検査版で，架空のデータを使って`screen-settings-passwords+png`を実行する．
`screen-settings-passwords+png.out`の`conditions.detail`は，表示した値が検査用の値と一致し，
`passwords-revealed`があることを示す．詳細の撮影前に値を伏せる．
`settings-passwords-detail`では`passwords-hidden`があり，`passwords-revealed`が表示されていないことを確かめる．

`conditions`の`discard_prompt`，`keep_editing`，`filtered_back`で，編集中にBackを押すと
破棄の確認が出ること，Keep Editingで入力が残ること，Discardで絞り込み後の一覧に戻ることを確かめる．認証は模擬する．

## Air Trafficの移動先メニュー

VMの終了検査で新規データベースを使い，`screen-settings-air-traffic+png` を実行する．
ゲストでの引数は `--ararat-screen=settings-air-traffic` である．イベント送信と画面収録を許可し，撮影中は設定ウィンドウに他の窓を重ねない．

`screen-settings-air-traffic+png.out` の `images` で次のキーに対応するPNGを順に確認する．
ファイル名には `ararat-prompts-settings-air-traffic-` に続いてキーとUUIDが入る．

1. `settings-air-traffic` には，`example.com` を追加する前のRoutesが写る．
2. `settings-air-traffic-row-menu` では，追加した `example.com` の行で移動先メニューが開いている．
3. `settings-air-traffic-default-before-press` では，行のメニューが閉じ，保存した移動先が見える．
4. `settings-air-traffic-default-menu` では，Default destinationのメニューが開いている．

検査はメニューの追跡開始から0.2秒待って撮影し，Most Recent Spaceを選ぶ．
撮影の成否だけではどのメニューが開いたか分からないため，2枚目と4枚目でメニューの位置とMost Recent Spaceの表示を確認する．
`conditions` の `capture`，`row_destination`，`default_stored`，`default_routes`，`command_bar_ime` がすべて真で，`failed_conditions` が空であることを確認する．

## Peekのキーボードナビゲーション

使い捨てのVMでC1とC2をそれぞれ確認する．[Little Windowのテストページ](vm-checks.md#little-window-keyboard-navigation)と，そこへのリンクを用意する．リンクをShiftクリックしてPeekを開く．システム設定の「キーボード」で「キーボードナビゲーション」を切にし，Tab，Shift-Tab，スペースキーの動作が変更前と同じことを確認する．以降は設定を入にする．

1. Firstに `a b` と入力する．TabでInner 1，Inner 2，Trapの順に移動する．TrapではTab，Shift-Tabのどちらを押しても値がHandledに変わり，フォーカスが残る．
2. LastをクリックしてTabを3回押す．「Open as Tab」，「Close Peek」の順に枠が表示され，Firstにカーソルが移る．Shift-Tabで逆順にLastへ戻る．枠は同時に1つだけ表示され，無効な矢印には移らない．
3. 履歴の確認用にページに `<a href="#one">One</a><a href="#two">Two</a>` を追加する．Peekを開き直し，One，Twoの順にクリックする．「Back」でスペースキーを少し長く押す．履歴を1件だけ戻り，URLの末尾が `#one` になる．Tabで「Back」，「Forward」，「Open as Tab」，「Close Peek」の順に移動する．「Forward」でスペースキーを押し，URLの末尾が `#two` に戻ることを確認する．非表示か無効なボタンは飛ばす．
4. 「Close Peek」でスペースキーを長押しするとPeekだけが閉じる．開き直して「Open as Tab」で長押しするとタブが1つだけ開く．Escapeと⌘Oでもそれぞれ確認する．
5. 2つのタブでそれぞれPeekを開く．バーにフォーカスがある状態でタブを切り替え，Tabを押す．Peekを閉じた直後，狭い分割，全画面でも試す．表示中のページかそのバーにフォーカスが移り，ペインの枠線がPeekの上に重ならないことを確認する．
6. Accessibility Inspectorで「Open as Tab」をポインタで指定し，次にウィンドウのルートからPeekのグループを展開する．Tabで移動する前後に，両方の結果をボタンの一覧と比較する．名前が「Open as Tab」，役割が `AXButton`，識別子が `peek-open-as-tab` で，`AXPress` が使えることを確認する．「Close Peek」も含めて役割，タイトル，説明，識別子，フォーカスの有無，親要素の階層を記録する．一覧に出ない場合は，絞り込み前のAXツリーと抽出条件を保存する．説明だけで抽出していないか，タイトルに名前があるか，どの親要素から子が列挙されないかを確認する．枠のない停止位置では，フォーカス中のAX要素を記録する．マウスで開けるだけでは合格としない．

## Little Windowのキーボードナビゲーション

使い捨てのVMで，[Little Window keyboard navigation](vm-checks.md#little-window-keyboard-navigation)のテストページをLittle Windowで開く．
システム設定の「キーボード」で「キーボードナビゲーション」を切にしてから入にし，それぞれの設定でFirstに `a b` と入力する．
空白が入り，バーのボタンが作動しないことを確認する．以降は設定を入にする．

1. Lastをクリックし，Tabで「Copy Link」に移動する．スペースキーを少し長く押して離す．コピーの通知が1回だけ表示され，FirstにペーストするとページのURLが入ることを確認する．
2. FirstからShift-Tabで「Choose a space」に移動する．スペースキーを1回押すとSpaceのメニューが開き，開いたままになることを確認する．Escapeで閉じる．
3. [Little Window site and destination](vm-checks.md#little-window-site-and-destination)の手順3で，テスト用の認証情報を送信する．保存を拒否せずにダイアログを閉じる．TabとShift-Tabの両方向から鍵のボタン「Save Password…」に移動し，「Copy Link」と同じフォーカスの枠が見えることを確認する．幅240，320，400 ptでも枠を確認する．スペースキーを1回押すと，保存ダイアログが1回だけ開くことを確認する．

## Little Windowのプロファイル切り替え

`screen-little-window@windows` の `profile_switch` では，切り替え後に同じURLを開いたProfile 1のLittle Windowが1つだけ残り，呼び出し元の窓がDefaultのままであることを確認する．
`LittleWindowNavigationTests.swift` のテストでは，再試行の時刻を指定する．
切り替え中はプロファイルボタンが無効になり，重ねて選んでも切り替えは増えない．元のLittle Windowを閉じると再試行を取り消す．
再オープンを拒否された場合や10秒の期限が切れた場合は，元の窓にページが残り，「プロファイルを切り替えられませんでした」と表示され，再度選べるようになる．
再試行が成功する際に外部URLも渡し，それぞれのURLが別の窓で開くことも確認する．

## Little Windowの重なり順

使い捨てのVMでイベントの送信を許可し，TextEditを終了してから `screen-little-window+png@windows` を実行する．
検査では外部URLを渡すたびに，先にTextEditで一時文書を開く．入力を挟まない場合，新しい窓がキーウィンドウになり，手前から新しい窓，TextEdit，既存のLittle Windowの順に並ぶことを確認する（`external_window_key`，`external_window_order`）．

3回目と4回目は，別の外部URLを処理中の状態を検査で再現し，受信したURLをキューに保留する．
既存のLittle Windowで3回目はクリック，4回目は右矢印キーを受け取る．
Araratがアクティブなまま，入力前に有効だった窓順の復元候補が無効になったことを確認する（`click_cancelled_restore`，`key_cancelled_restore`）．
検査が入力前に既存の窓を前面に出した場合は，`details` の `before_click_forced` または `before_key_forced` が `true` になる．

`external_after_click` と `external_after_key` では，それぞれフェーズ32で外部URLの処理が完了し，キューが空で，新しい窓がキーウィンドウになった最初の時点から，最長2秒間，検査のたびに窓の状態を取得する．
初回を含むいずれかの観測で，Araratがアクティブで，新しい窓がキーウィンドウであり，手前から新しい窓，既存の窓，TextEditの順に並んでいれば合格とする．
新しい窓がキーウィンドウでなくなっても単調時計で計時を続け，2秒を過ぎてから条件がそろった場合は不合格とする．4回目の窓は判定後に移動する．

`screen-little-window+png.out` の `details` で両項目を開き，初回の記録（`first`）と最終回の `front_to_back`，`text_edit_index`，`active`，`key`，`uptime` を比較する．
経過時間（`elapsed`）と時間切れの有無（`timed_out`），合格時は条件がそろった時刻（`matched_uptime`）を確認する．時間の単位は秒である．

次にTextEditを前面に出し，背後のLittle Windowの見えている部分をクリックして前面に出す（`click_activation`）．
New Little Windowを実行した後，上と同じ2秒の間に，新しい窓，既存の窓，TextEditの順になることを確認する（`in_app_window_order`）．
`details` に窓番号を手前から順に記録する．検査後にTextEditが終了し，一時文書 `little-window-*.txt` が残っていないことを確認する．

## 全画面表示とウィンドウボタン

ゲストのコンソールで`--ararat-check=fullscreen`と`--ararat-screen=fullscreen`を別々に実行する．実行ごとに新しいプロファイルとデータベースを使う．前者は全画面表示を模擬する．後者はAppKitで全画面表示に切り替えるため，画面のロックを解除しておく．

画面検査の各記録で，`close`，`minimize`，`zoom`がすべて存在し，それぞれの`alphaValue`が1であることを確認する．

| 記録 | AppKitの3ボタンの状態 |
| --- | --- |
| `lights_normal` | 全画面表示に入る前は非表示 |
| `lights_escape` | Escでページの全画面表示を終了した後は非表示 |
| `lights_resized`，`lights_restored` | 窓幅を変更した後も元の位置と大きさに戻した後も非表示 |
| `lights_browser` | ブラウザの全画面表示中は表示し，サイドバーのボタンは非表示 |
| `lights_shortcut` | ⌃⌘Fでブラウザの全画面表示を終了した後は非表示 |
| `lights_green`，`lights_docked` | 緑ボタンでページの全画面表示を終了した後もサイドバーを固定したときも非表示 |

タイムアウト時は`completed`内の記録を参照する．窓幅は`setFrame`の前後の`width`で比較する．窓の縁をドラッグする操作は検査対象外である．

## Todayメニューとお気に入りのfavicon

新しいテスト用プロファイルで画面検査を実行する．ゲストの引数は`--ararat-screen=sidebar-rows`である．

```sh
vm-u16matrix.sh "$PWD" "$BUNDLE_DIR" "$OUT" "$BUILD_ID" . exit 'screen-sidebar-rows+png'
```

`exit/screen-sidebar-rows+png.out`で`ok=true`かつ`failed_conditions`が空であることを確認する．`images`に記録された各パスのファイル名と末尾が一致するPNGを探す．

1. `tab-menu`の8項目を`details.today_menu.titles`と照合する．末尾の「Archive Tabs Below」の下に余白があり，有効状態が`below_enabled`と一致することを確認する．撮影時は末尾の項目をtoday-bの行に合わせるため，通常の右クリック時の位置は検査しない．
2. 以下の4枚を`details`の同名の記録と照合する．4件の`id`，`parent`，`saved_url`はそれぞれ同じで，`id`は複製元の`details.source`と異なる．検査ではTodayの`http://localhost:<port>/switcher/red?favicon`を複製し，お気に入りに移す．先に開いたページのホスト名は`127.0.0.1`なので，同じホスト名の別ページを検索しても先の画像は使われない．
3. `favorite_saved`では黄色のアイコンが見え，`unloaded=true`，`selected=false`で，`live`と`owner`が空である．`favorite_live`では選択したタイルに黄色のアイコンが残る．ここからの3件は`live`と`owner`にそれぞれ同じ空でない値が入る．
4. `favorite_unread`では背面のタブがdata URLを読み込み，タイトルが「Changed」になる．黄色のアイコンが消え，未読の点が付くことを確認する．`favorite_read`では再選択で点が消え，黄色のアイコンも表示されない．

この検査ではURLの完全一致と同じホスト名での再検索を区別できない．再起動後の保存状態は未確認である．お気に入りの検査では音声再生もミュート操作も行わない．

## タブ切替時のフォーカス

`screen-keyboard`では，選択中のタブを閉じた直後に，次に選択されたタブのレンダラーがフォーカスを得ることを確認する．フォーカスを確認してから全画面表示を要求する．
`screen-split-focus`では，サイドバーでの切替後と，切替中にキー入力を受けていたコマンドパネルを閉じた後に，選択したペインへ入力が届くことを確認する．

`split-focus`と`screen-split-focus`では，`sidebar_leaves_split`が成功することを確認する．
Home1，Home2，Leftの順に開き，ウィンドウを1200×800に変更する．**Tabs → Add Split View**を選び，右のペインでRightを開く．サイドバーのHome2を押し，エンジンがHome2をアクティブにしてからマウスボタンを離す．1回のクリックでHome2のページが表示され，区切り線とフォーカス枠が消えることを確認する．
従来の`single_after_split`は`workspace.select`を直接呼ぶため，サイドバーがドラッグに備えて表示更新を保留する間に選択が完了する場合を検査できなかった．

手動検査では，`autofocus`付きの入力欄を持つページを2枚開く．タブを切り替え，ページをクリックせずに入力する．最初のタブに戻り，そのページの入力欄で入力を再開できることを確かめる．プライベートウィンドウでも同じ操作を行う．Little Windowでは，`autofocus`付きの入力欄を持つページを開き，表示後すぐに入力できることを確認する．

Findバーにフォーカスがある状態で選択タブを切り替え，入力が検索語に反映されることを確かめる．コマンドバーと，サイドバーのURLボタンから開くURL編集モードでも同じ操作を行う．いずれも編集欄を開いたまま切り替え，次のキー入力がその欄に届くことを確認する．パネルを閉じた後は，選択中のページに入力が届くことを確かめる．

## Clear Archiveのキーボードナビゲーション

確認の一覧がスクロールする件数をArchiveに用意した，VMのテスト用プロファイルを使う．システム設定の「キーボード」で「キーボードナビゲーション」を入にしてAraratを起動する．LibraryのArchiveで「Clear Archive…」を開き，一覧の先頭が表示され，Cancelにフォーカスがあることを確認する．

- Tabを9回押し，Clear Archive → 一覧 → Cancelの順で3周することを確認する．CancelからShift-Tabを9回押し，一覧 → Clear Archive → Cancelの順で3周することを確認する．
- Cancelで閉じ，設定を切にしてAraratを起動し直す．同じ確認を開き，TabとShift-Tabをそれぞれ6回押す．どちらの方向でも一覧とCancelを3周することを確認する．
- 両設定で，一覧に入るとフォーカスの枠が表示され，出ると消えることを確認する．一覧を途中までスクロールしてから同じ操作を繰り返し，一覧に入るときと出るときにスクロール位置が変わらないことを確認する．最後にCancelで閉じる．

## 権限復元バブルの撮影

`keyboard-screen-default`またはVMの追加検査`screen-keyboard-mainscope`でフェーズ232を再現する．PNGとビュー階層もログと一緒に持ち出すには，`screen-keyboard-mainscope+png`を指定する．検査名に対応する`.out`で`restore_bubble_capture`を読む．

`state`には，観測したバブルのフレーム，ホストウインドウのフレーム，アンカー座標，レイアウト方向，表示状態が入る．`visible=true`を観測すると，バブルのフレームを読み取り，幅を`width`，高さを`height`に記録する．`width_ok`，`height_ok`，`anchor_ok`，`window_matched`，`screenshot_ok`の順に判定する．合格は`true`，失敗は`false`，手前の判定で止まったため未試行なら`null`になる．照合先は，表示中で観測したフレームと完全に一致するウインドウである．撮影は，不透明なピクセルを含む読み取り可能なPNGとビュー階層を保存できれば成功する．

検査は最初に一致した`window_number`を追跡する．フレームが同じで`alpha=1`の状態を2回連続で観測すると撮影する．撮影を開始できるのはバブルを開いてから2秒以内である．初回が`no_opaque_pixel`の場合に限り，この期限内に次の観測以降で1回だけ再撮影する．バブルは開き直さない．

最新の観測は`stage`と`elapsed_ms`で確認する．`attempts`には撮影ごとの結果とバブルを開いてからの経過時間が入る．空の配列は未撮影を示す．`screenshot_ok`が`null`なら，位置や寸法の判定に加え，`timeout`や`window_changed`も確認する．

`screenshot_ok=false` のときは，`screenshot_failure` でその撮影が失敗した段階を確認する．
`setup` は撮影の準備，`launch` は `screencapture` の起動に失敗したことを示す．
`exit` の場合は `screenshot_exit_status` で終了ステータスを確認する．
`missing_file` は `screencapture` が終了コード0で終了してもファイルがなかったことを示す．
`invalid_png` はファイルが存在し，読み込み，PNGの検証，デコードのいずれかに失敗したことを示す．
`no_opaque_pixel` はデコードに成功し，アルファ値が255の画素がなかった場合に記録する．
`json_write` はビュー階層のJSONを保存できなかったことを示す．

撮影に成功すると5つの判定がすべて`true`になり，`screenshot`は`restore_screenshot`と一致する．`error="restore bubble capture"`が出たら，判定順で最初に`false`になった項目を確認する．表示待ちで時間切れになった場合，最後の観測は`visible=false`となり，5つの判定はすべて`null`になる．`restore_bubble_capture`自体がなければ，`.err`で到達したフェーズを確認する．

## ページ内検索の読み上げ

`FindBarTests.swift`が確認するのは，アクセシビリティのAPIに渡す要素，通知名，内容までである．VoiceOverが読むかは，使い捨てのクローンで字幕パネルを見て確認する．

1. `defaults write com.apple.VoiceOverTraining doNotShowSplashScreen -bool true`の後，`open -a /System/Library/CoreServices/VoiceOver.app`を実行し，左下のパネルにVoiceOverがオンと出るまで待つ．
2. Cua Driverのデーモンとセッションを開始し，`cua-driver call set_agent_cursor_enabled '{"session":"u","enabled":false}'`でカーソルを隠す．
3. 先にテキストエディットで入力する．1文字ずつパネルに出なければ，以降の検索の結果は判定に使わない．
4. 一致が12件あるページで⌘Fを押す．⌘Aで共有の検索語を置き換え，`press_key`と`"delivery_mode":"foreground"`で1文字ずつ入力する．パネルには最新の文だけが出るので，`get_desktop_state`で1秒に約3回撮影する．
5. 入力の後に`1 of 12`，Return，⇧Return，次へのボタンの後に新しい位置，一致が無い検索語で`Not found`が出ることを求める．

## Findの検索中に表示されるスピナーの観測（任意）

通常のキーボード検査とは別に，`vm-u16matrix.sh WORKTREE BUNDLE_DIR OUTDIR BUILD_ID '' exit 'screen-find-pending+png'`を実行する．ゲストでは`--ararat-screen=keyboard --ararat-find-pending-check`を指定し，通常の検査とスペース切替検査のフラグは付けない．検索欄が空で一致件数が0件の状態から，ローカルページ`/find-large`に20万回出現する`ararat-pending`を1回だけ検索する．この検査に限り，検索開始時と同じタブとプロファイルで検索欄が検索語と一致し，1件以上見つかれば，今回の検索結果とみなす．要求IDは診断にのみ使う．Findバーは検索前とリセット後に`-1`を返す．初回の要求IDは`0`になり得る．

`screen-find-pending+png.out`の`case`が`find-pending`であることを確認する．`find_pending_request_before`は検索直前のFindバーの要求IDである．最初の観測値`find_pending_first`と最後の観測値`find_pending_last`を比較する．どちらも検索要求からの経過時間（`elapsed_ms`），Findバーの要求ID（`request`），検索欄と`ararat-pending`の一致（`text_matched`），Findバーの最終通知フラグ（`raw_final`），一致件数（`matches`），対象ウィンドウでのスピナーの表示状態（`spinner_visible`）を記録する．`find_pending_elapsed_ms`は最後の`elapsed_ms`と等しく，ポーリングの待ち時間と撮影時間を含む．

次の時刻は同じ検索要求からの経過時間をミリ秒で示す．各状態を一度も観測しなかった場合は該当するキーを省く．

| キー | 初めて観測した状態 |
| --- | --- |
| `find_pending_first_new_request_ms` | 検索欄の内容にかかわらず，要求IDが`find_pending_request_before`を上回った． |
| `find_pending_first_current_ms` | 検索開始時と同じタブとプロファイルで検索欄が検索語と一致し，1件以上見つかった． |
| `find_pending_first_spinner_ms` | 要求IDや検索欄の内容にかかわらず，スピナーが表示された． |

今回の検索結果で`raw_final=true`を観測すると，要求IDが変わらなくても`find_pending_final`がtrueになる．15秒経過後の最初の観測でfalseなら，タブ，プロファイル，検索欄，一致件数，最終通知フラグを確認する．時間切れだけでは検索の所要時間は分からない．

検索開始から0.25秒以上経過し，今回の検索が処理中でスピナーが見えていれば，検査は1回だけ撮影を試みる．保存に失敗しても，撮影を試みれば`find_pending_capture_attempted`はtrueになる．撮影の前後とも，検索開始時と同じタブとプロファイルで検索欄が検索語と一致し，一致件数が1件以上で，`raw_final=false`のままスピナーが表示されていることが撮影の条件である．この条件を満たし，画像を保存できた場合に限り，`find_pending_captured`がtrueになる．`find-pending_screenshot`の画像でスピナーが見え，件数欄が空であることを確認する．検索が早く終了するなどして撮影できなかった場合はfalseになり，表示は未確認のまま検査を正常終了する．終了コード0だけでは撮影の成否は分からない．

## 未読み込みの分割に表示する保存済み favicon

`vm-u16matrix.sh "$PWD" "$BUNDLE_DIR" "$OUT" "$BUILD_ID" . exit 'screen-split-commands+png'`でVMの終了検査を実行する．ゲストの起動引数は`--ararat-screen=split-commands`である．3ペインの検査後，127.0.0.1の`/switcher/red?favicon`を開き，黄色のfaviconが付くまで待つ．Add Split Viewで右にペインを追加し，localhostの`/search`を開く．`duplicateItem`で分割を複製し，複製は選択しない．

`screen-split-commands+png.out`で，`ok`と`conditions`内の`unloaded_split`，`saved_favicon`，`no_favicon`，`capture_unloaded-favicon`がすべて真であることを確認する．`unloaded_favicon.ids`には複製した分割，左ペイン，右ペインの順でIDが並ぶ．`unloaded`には3件すべてが含まれ，`live`は空で，`icons`には左ペインのIDだけが入る．終了検査の出力から，名前の末尾が`images.unloaded-favicon`のファイル名と一致するPNGを開く．元の分割のすぐ下にある未選択の行で，左に黄色のアイコン，右に地球儀が見えることを確かめる．

## Safe Storageの起動時検査

使い捨てVMに検査対象のアプリを配置する．ロックを解除したGUIセッションで，バンドル内の実行ファイルを指定して次を実行する．

```sh
bash macos/scripts/check-safe-storage.sh ~/ararat-app/Ararat.app/Contents/MacOS/Ararat --alert
```

モックのキーチェーンを使って永続Cookieとパスワードを保存し，SQLiteの両方の行に暗号文が入ったことを検査する．同じ一時プロファイルでキーチェーンへのアクセス取り消しを模擬し，終了コードが44で，暗号文が前と一致することを検査する．拒否後もプロファイルが開いた場合は，失敗を報告する前に両方のストアを読み出す．これにより，暗号文の比較でCookie行の削除を検出できる．最後の起動で両方を読み出し，保存時の値と比較する．検査が表示するのは比較結果だけである．

`--alert`を指定すると，もう一度取り消しを模擬し，製品と同じアラートを表示する．**Retry**を押し，新しい起動の試行でアラートが再び表示されることを確かめる．次に**Esc**で**Quit**を実行し，ブラウザウィンドウが開かずに正常終了することを確かめる．この検査中，モックは毎回アクセスを拒否する．自動実行では`--alert`を省く．

## Previewの通知表示

ビルド済みバンドルに対し，`uv run --script macos/scripts/check-bundle-branding.py <Ararat.app> <Chromium out/Ararat>`を実行する．表示名，アイコンの内容，ローカライズ済みの権限説明と，英語・日本語のlocale packにある対象のリソースIDを確認する．

初回起動を調べるときは，使い捨てVMで未使用のGUIアカウントか，新しいbundle IDを割り当ててアドホック署名した検査用コピーを使う．通知センターがアプリ名とアイコンを取得できるよう，コピーは起動前にLaunchServicesに登録する．プロファイルとワークスペースには別々の一時パスを指定し，`--use-mock-keychain`を渡す．`SystemNotifications`は有効にする．`log stream --level info --predicate 'process == "usernoted"'`で記録し，`bash macos/scripts/check-notification-permission-log.sh <ログ> <検査用bundle ID>`を実行する．Araratの名前とアイコンが付いた許可バナー1件を撮影し，許可を与えずに閉じる．

## ページ翻訳

ゲストのネットワークアダプターを切断し，ログイン中のGUIセッションから
`macos/scripts/check-translation-screen.sh /path/to/Ararat.app/Contents/MacOS/Ararat`
を実行する．検査ページはゲスト内のループバックHTTPサーバーが配信する．
結果のJSONには，使用した翻訳器（導入済みのApple言語対または模擬翻訳器），
スクリーンショットのパス，プライベートページの識別子が一時プロファイルやワークスペースDBに残ったかを記録する．

検査ページには，同じ言語のiframeがある．Araratが翻訳するのは主フレームだけなので，iframeの文は原文のまま残る．

翻訳はAppleの端末上のフレームワークで行うので，差し替えられるサーバーの宛先は無い．
クローンには言語データが無く，検査は模擬翻訳器でメニュー，ページの書き換え，**Show Original**を確認する．
失敗時の動作は，検査とは別にページを開き，**Translate to …**を選んで確認する．
macOSが**Download Languages to Translate**を表示する．**Done**で閉じると，原文のままで，同じ翻訳をもう一度選べる．

シェルから検査を起動すると，macOS 27.2.1が`bash`や`sshd-session`に画面収録を許可するかを尋ねることがある．
答えずに残す．この確認がキーウインドウを奪って検査が時間切れになることがあるので，クローンの最後に流す．

## Quitのショートカットと終了確認

ロックを解除したゲストのコンソールで，通常の検査用バンドルの実行ファイルを`app`に指定する．
macOS 27.2.1と26.4で，引数ごとに新しいクローンと一時プロファイル，DBを用意する．変更した割り当てはDBに残る．
ブラウザを前面に置き，合成キー入力には米国配列を使う．

```sh
flag=--ararat-quit-confirm-check
run=$(mktemp -d "$TMPDIR/ararat-quit.XXXXXX") || exit 1
"$app" --ararat-screen=quit "$flag" --use-mock-keychain \
  --user-data-dir="$run/profile" --ararat-db="$run/workspace.sqlite"
```

合格条件は終了コード0，`ok: true`，失敗した条件がないこと，終了確認パネルの検査が3回とも成功することである．
既定の⌘Qでは`closing_after_offset`が`[true,true,false,true,true]`と一致することを確認する．
残りの2件では`quit_binding`，`quit_steps`，`conditions.quit_binding`も確認する．
検査では保存した設定を読み直し，Quitメニューのキーと照合する．
⌘Qを押しても終了確認が始まらず，パネル上で押しても終了が確定しないことを確認する．

`quit_dispatches`で取り消した試行を含む3回の記録を確認する．
Chromiumはメニューを点滅させるため，Quit項目のactionを一時的に`cr_executeDummyCommand:`に変更する．
この経路では`flash, didSend, deferred`の順に記録される．
メニューから`terminate:`を実行すると，`terminate`に続いて`didSend`と`deferred`が順不同で1回ずつ記録される．
検査はStayの後にブラウザをキーウィンドウに戻し，メニューを更新してから再試行する．
時間切れの場合は`quit_state`を確認する．

`quit_paths`には取り消した試行を除き，終了を承認した順に経路を記録する．
各試行を同じプロセスのlifecycleログと照合する．メニュー経由（`menu`）では終了確認の
`deferred`の直前に`appkit_terminate origin=menu`が1件あり，Chromium経由（`chromium`）では0件である．
同じキーでも再試行で経路が変わることがある．`closing_after_offset`では`chromium`で`true`が2回，
`menu`で1回，試行の間にStayの`false`が1回必要である．
例えば`["chromium","menu"]`なら`[true,true,false,true]`，割り当てを解除した場合は
2回とも`menu`で`[true,false,true]`となる．

- `--ararat-quit-confirm-check=rebound`では⇧⌘Kでパネルを開く．確定時の記録は`oldKey, repeatKey, shortcut, accepted`である．
- `--ararat-quit-confirm-check=unbound`ではメニューのQuitでパネルを開く．確定時の記録は`oldKey, enter, accepted`である．

両方の検査で初回はEscで取り消す．次は終了を確定してページのbeforeunloadでStayを選び，再試行してLeaveを選ぶ．
検査にはショートカットの記録機能と合成したkeyDownを使う．初回の終了操作の前にブラウザに旧⌘Qを1回送る．
レンダラーでの受信回数は計測せず，keyUpは送らない．物理キーの操作，Sparkleのインストール失敗・取消後の⌘Q，
ログアウトと再起動は手動で確認する．

### 別プロファイルの空のSpaceから終了する

上の手順で`flag=--ararat-quit-confirm-check=empty-profile`を指定する．
検査は2つの窓でDefaultのタブを開き，前面の窓をProfile 1のWorkに切り替える．
タブがないBrowserのコマンド処理を検査するため，Profile 1のBrowserが作成されてから⌘Qを送る．
終了確認でCancelを選ぶと，両方の窓が残り，前面の窓には引き続きWorkが表示される．
再度⌘Qを送ると確認が表示され，承認するとAraratが終了する．
終了コード0，`ok=true`，`quit_confirmation_panels=[true,true]`を確認する．

### デバッグ用のポートを付けて終了する

ゲストで`bash vm-run-in-console.sh 150 /bin/bash vm-debug-port-quit.sh /path/to/Ararat.app`を実行する．
既定の終了確認の検査を`--remote-debugging-port=9333`付きで繰り返す．Araratは，Cancelの後と，ページのbeforeunloadでStayを選んだ後は開いたままで，最後のQuitの後に終了する必要がある．
`true`の出力と終了コード0を確認する．プロセスが残った場合は，表示されたディレクトリの`stdout`に`timeout: true`と`will_shut_down: false`が記録される．
残ったプロセスは次の起動に応答せず，macOSの再起動も止める．
macOS 26.4では，クローンの起動後の最初の1回が，ポートの有無によらず，beforeunloadの確認が出る前に時間切れになることがある．
このとき`failed_conditions`に`dialog_seen`が入る．同じクローンで1回だけ流し直し，両方の結果を残す．2回目も落ちたら不合格とする．

## 設定のAboutに表示する更新状態

macOS 27と26.4のVMで，更新機能を接続していない開発ビルドを使う．
VMの終了検査で`screen-settings-about+png`（ゲスト引数`--ararat-screen=settings-about`）を実行する．
`screen-settings-about+png.out`で`ok=true`，`failed_conditions=[]`，`conditions.rows=true`，`conditions.capture=true`を確認する．
行の検出と撮影の成否だけでは更新状態を判別できないため，`images`の10枚のPNGを次の表と照合する．

| 画像キー | 見出しと詳細 | ボタンまたは進捗表示 |
| --- | --- | --- |
| `about` | Updates are unavailable | — |
| `about-notChecked` | No recent update check | Check for Updates |
| `about-checking` | Checking for updates… | スピナー |
| `about-upToDate` | Ararat is up to date · Checked … | Check for Updates |
| `about-available` | Ararat 1.2 is available | Check for Updates |
| `about-downloading` | Downloading Ararat 1.2… | 45%の進捗バー |
| `about-downloading-unknown` | Downloading Ararat 1.2… | 進捗率不明のバー |
| `about-ready` | Ararat 1.2 is ready · Restarting brings your windows back | Restart to Update |
| `about-failed` | Couldn’t check for updates · The Internet connection appears to be offline. | Try Again |
| `about-noCompatibleUpdate` | No compatible update · Requires a newer version of macOS. | Check for Updates |

最初の`about`では「Check for updates automatically」が無効で，残りの9枚では有効かつオンであることを確認する．
検査は最初の撮影後に模擬の更新状態を順に設定し，撮影完了時または撮影失敗時に元の更新機能に戻す．
ボタンやスイッチは操作しない．実際のSparkleの状態遷移，更新確認，ダウンロード，インストール，再起動は検査対象外である．

## Sparkle による Preview の更新と再起動

ホストのリポジトリ直下で検査用の Preview を作る．スクリプトは1000 と 1001 に
アドホック署名を付ける．Ed25519 の秘密鍵は `.scratch` に作り，終了時に削除する．
ゲストに渡すのは，出力された guest ディレクトリの中身だけである．

```sh
set -e
guest=$(direnv exec . env -u SDKROOT DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  CPATH=/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/clang/21/include \
  macos/scripts/build-vm-update.sh "$HOME/chromium-build/src/out/Ararat/Chromium.app")
```

ホストで `ARARAT_VM_STORAGE` を設定し，ゲスト OS ごとに次のコマンドを実行する．
モードごとに新しいクローンを使う．転送時に ZIP に隔離属性を付けない．
ゲストでは macOS 標準のコマンドと Ruby を使う．

```sh
mode=valid
unit=sparkle-$mode
macos/scripts/vm-unit.sh start "$unit"
share=$(mktemp -d "$HOME/ararat-vm-share/sparkle.XXXXXX")
ditto "$guest" "$share"
lume ssh --storage "$ARARAT_VM_STORAGE" --timeout 750 "ararat-$unit" \
  "ditto '/Volumes/My Shared Files/ararat-vm-share/${share##*/}' ~/sparkle-guest &&
   cd ~/sparkle-guest && bash vm-run-in-console.sh 700 /usr/bin/env ARARAT_TEST_VM=ararat-$unit /bin/bash vm-update-test.sh $mode"
```

ゲストは `http://localhost:8765/appcast.xml` と ZIP を `127.0.0.1` だけで配信する．
`http.log` では送信が完了した要求を確認する．スクリプトが起動するのは 1000 の一度だけである．
Sparkle が同じパスで 1001 を別の PID で起動することを確認する．
1000 と 1001 が同じ一時プロファイル，DB，mock keychain を使う．
合格には 1000 と 1001 の起動完了と正常終了の記録，更新後の `codesign --verify --deep --strict` の成功が必要である．

ゲストが表示したディレクトリからログを回収し，ホストで `macos/scripts/vm-unit.sh stop "$unit"` を実行する．
2 番目の手順を `mode=invalid` で繰り返す．Sparkle が署名を改変したフィードを拒否し，
ZIP を要求せずに 1000 が残ることを確認する．

`stay`と`leave`の終了コード3は**判定不能**を表す．
UserNotificationCenterが前面にあり，1000が復帰時の`active`か`frontmost`で時間切れになった場合に返す．
ランナーも時間切れになり，`timed-out`が`started-1000`と一致し，サーバーと1000がともに稼働中であることを条件とする．
`failed`があれば時間切れの後でも不合格とする．
終了コードを保持し，通常のログと一緒に`alert-before.log`，`alert-launch.log`，`alert-blocked.log`，`blocked.log`を回収する．
検査用ヘルパーはウィンドウ情報を読み，既に許可がある場合だけアクセシビリティの情報も読む．
前面にあった同じPIDから取得した文面がPreviewのLocal Networkの英文と一致した場合に限り，確認の種類を記録する．
`ax=false`でウィンドウの題からも判別できない場合，`prompt=unknown`のままゲストのVNC画面と照合する．
infoレベルのログは時間切れまでに消えることがあるため，別途，起動前からストリームで採取する．

確認が表示されている間に，ホストの別端末で同じ`unit`を指定する．権限設定の手順は実行せず，`lume ls`にある対象クローンの値を`CUA_VNC_SERVER=127.0.0.1:PORT`と`CUA_VNC_PASSWORD`に設定する．
`cua-driver permissions vnc shot ".scratch/$unit-$(date -u +%Y%m%dT%H%M%SZ).png"`でゲスト画面を保存し，
ゲストOS，モード，PIDとともに質問，説明，ボタンの表示を原文のまま記録する．読めない箇所は不明とする．
ボタンの操作，確認を閉じる操作，権限の変更，同じクローンでの再試行は行わない．

Sparkleからの終了要求を取り消した後の⌘Qを調べるには，新しいクローンで
2番目の手順を`mode=stay`に変えて実行する．転送元は同じ`$guest`である．
1000は`http://127.0.0.1:8765/stay`でbeforeunloadを有効にしてから，
署名済みの1001への更新に伴う再起動を要求する．検査版は「Stay」を押し，
同じPIDとタブで終了処理が解除された後に，合成した⌘Qを1回送る．

両OSでクローンを停止する前に，ゲストが表示したディレクトリから`events`，`started-1000`，
`relaunch`，`observed`，`timed-out`，`failed`，`http.log`，`browser.log`，`lifecycle.log`のうち生成されたものを回収する．
VMの停止時にヘルパーが終了し，`browser.log`にエラーが残る場合がある．
検査版はモーダル表示と終了処理の状態変化を最長150秒間，同じログに記録する．
ランナーは再起動予告から最長160秒間待つ．
「Stay」の後にPreviewが非アクティブか背面にある場合，ゲストのヘルパーが実行中のPreviewのPIDを指定して1回だけ前面化を要求する．
検査版は⌘Qの送信前に，前面のPID，アプリのアクティブ状態，ブラウザのキーウィンドウとその表示状態，終了確認の設定，Quitメニューのショートカットを確認する．
復帰しないときは`browser.log`のUTC時刻，`gate`，各条件の実測値を確認する．

検査中はゲストを操作しない．ランナーは失敗時も1000のPIDのログを取得する．
検査版が操作を始める前に，`sparkle_vm will-relaunch`に続いて，最初の終了要求
`appkit_terminate origin=other`，`quit_confirmation origin=sparkle outcome=bypassed`，
`quit_termination_accepted`が順に1回ずつ必要である．Swiftは終了のApple eventが見えず，
Sparkleの更新中として確認を省略したときに`quit local sparkle`を記録する．
これらの記録から要求元を直接識別することはできない．

検査版は同じホスト，タブ，`liveId`であることを確認する．再起動の要求前と「Stay」を押した後に，
終了イベントの発火が必要かを確認する．ダイアログの表示中は不要と判定される場合がある．
Chromiumが終了処理で全ウインドウを閉じていて，終了確認が保留中でない場合に限り，
ホストとは別のモーダルウインドウが表示されるのを待つ．
英語環境で表示中かつ有効なボタンが「Leave」と「Cancel」（Esc）の2個だけなら，「Cancel」を押す．
検査版は両ボタンのキーを記録する．「Leave」のキーは27.2.1ではReturn，26.4では空であり，判定には使わない．
合成⌘Qを送る前に`quit_appkit_cancelled`とタブの復帰を確認する．
停止した場合は`browser.log`の末尾で`gate`，ウインドウ番号，ボタンの状態を確認する．キーウインドウかどうかは記録だけに使う．

検査版は合成⌘Qの送信中に終了判断が呼ばれるまで，同じ終了項目を監視する．
Chromiumは項目を一時的に強調表示するために，actionを`cr_executeDummyCommand:`に差し替える．
その開始と完了が順に1回ずつあり，2回目の`appkit_terminate`がない場合に限り，
Chromium経由と推定する（`cmd-q chromium flash didSend`）．
`cmd-q menu terminate`では，`terminate:`の実行中に終了判断が呼ばれ，
エンジンが`appkit_terminate origin=menu`を1回記録する必要がある．
`appkit_terminate origin=other`の再出現，未知のaction，経路の混在，通知の欠落，重複，順序違いがあれば判定できない．
Sparkleの再起動予告による確認の省略は，最初の終了要求で使い切る．
「Stay」で取り消した後は，新たな予告がない限り，インストーラの再試行にも通常の確認条件を適用する．

`stay`の合格には，更新サイクルが続いている間に⌘Qで確認が出る必要がある．
`Observed Cmd+Q confirmation: shown`と，保留と取消で同じorigin（`menuKeyboard`または`other`）を確認する．
検査版は確認を取り消し，同じPIDの1000でbeforeunloadが有効なことを確かめる．
2回目もSparkleの確認を省略した場合は，直ちに`bypassed`と`failed`を記録して不合格とする．
確認の表示前にサイクルが終わった場合や記録が不足した場合も合格にしない．
出力には`cycle-finished`の位置を記す．記録がない場合は`will-relaunch`から最後のイベントまでを観測区間として示す．
検査後もインストーラが動いている場合がある．

手動終了後の更新は，新しいクローンで2番目の手順を`mode=leave`に変えて別に観測する．手動で再起動しない．
検査版は「Stay」後の⌘Qで確認を承認し，同じ条件でbeforeunloadの「Leave」を押す．
保留と承認で同じorigin，終了の受理，元のPIDの正常終了を確認する．
この場合は`observed`を待たず，先のログと`exited-1000`，`observation.log`を回収する．
`restart`，`started-1001`，`exited-1001`があれば併せて回収する．

ランナーは終了を検出してから60秒待ち，再起動の有無にかかわらず元のパスの`CFBundleVersion`を読む．
ログには終了記録と観測終了の時刻をUTCで記す．自動再起動を検出した場合は新しいPIDとプロセス開始時刻も記す．
起動完了の記録があればその時刻も示す．記録の不足や不一致と，観測中に再起動がなかった場合を区別する．
再起動がなくても観測は成立する．インストールされたビルド番号と再起動の有無は合否に含めない．

## 終了の取り消し

使い捨ての VM で通常の窓を2つ開く．各ホストの `checkClosingEvents()` について，開始時の件数より後の通知を重複も含めて記録する．
`checkTryingToQuit()` と `isClosingAll()` も記録する．表の T は true，F は false を表す．「留まる」を選んだ場合の通知列を照合するときは，beforeunload を処理するページを1枚だけ開く．

| 終了の入口 | 確認で取り消す | ダウンロードを待つ | 許可する | 許可後に「留まる」を選ぶ |
| --- | --- | --- | --- | --- |
| AppKit またはコマンドバー | 通知なし | 通知なし | T | TF |
| Chromium の AttemptUserExit | 通知なし | TF | TT | TTF |
| Chromium の AttemptExit | Swift の確認なし | TF | TT | TTF |

Swift の終了確認は `AttemptUserExitConfirmed` を呼ぶ前，または AppKit が終了処理を続ける前に行う．
Chromium の `AttemptExitInternal` は最初の T を送り，Mac 側の処理を同期で呼ぶ．
Mac 側は先行通知の有無をコントローラに伝え，コントローラはブラウザを閉じる場合にだけ2回目の T を送る．
ダウンロード中のプロファイルにブラウザがなく，`g_ararat_reopen` が新規作成を止めた場合も，待つと NO が返る．
ここで F を補うのは，先行した T が有効な場合だけである．確認中に別の通知が入ればそちらを優先する．
通知には要求 ID がないため，実際の終了と個別の閉鎖が重なると，終了の取り消しで個別の閉鎖も取り消される．

1. 表の右列の引数で各検査を個別に実行する．
   画面検査で「留まる」を選んで再試行したときの `closing_after_offset` は `[true, true, false, true, true]` になる．
   終了確認を取り消しただけでは通知は増えない．ページを閉じる処理を戻すときは，別のブラウザからも F が届く場合がある．

   | 検査名 | 検査用の引数 |
   | --- | --- |
   | `quit-cancel` | `--ararat-check=quit-cancel` |
   | `quit-multiple` | `--ararat-check=quit-cancel --ararat-multiple-quit-check` |
   | `close-multiple` | `--ararat-check=profiles --ararat-multiple-close-check` |
   | `quit-split` | `--ararat-check=quit-cancel --ararat-split-close-check` |
   | `screen-quit` | `--ararat-screen=quit` |
   | `screen-quit-confirm` | `--ararat-screen=quit --ararat-quit-confirm-check` |

2. 終了を妨げるダウンロードを開始する．コマンドバーから新しいタブで `chrome://quit` を開く．
   エンジンのログに `origin=engineAttemptExit` があることを確認してから，AttemptExit の検査として扱う．
   Chromium の IDC_EXIT も試し，確認ログで実際の入口を特定する．URL またはコマンドを使えない場合は記録し，VM の検査用コードでエンジンの AraratQuit から AttemptExit を呼ぶ．
3. 「待つ」を選び，`quit_downloads_cancelled` を確認する．ダウンロード中のプロファイルの最後のブラウザを閉じて繰り返し，ブラウザがない分岐をデバッガで確認する．
   それぞれ AppKit から直接終了した場合と比べる．確認中に再度 Chromium から要求しても通知は増えず，取り消した後に再試行すると新しい通知列が始まる．
4. 取り消すたびに，どちらの窓も両フラグが false に戻ることを確かめる．各窓で別のタブを選び，コマンドバーから再び終了を選んで取り消す．
   片方の窓を閉じ，タブの引き継ぎとその窓だけの記録削除を確認する．別の試行で窓 B の引き継ぎを保留し，窓 A の個別の閉鎖を取り消してから保留を解く．
   B は閉じ終わる必要がある．終了のために両窓を閉じていた場合は「留まる」で両方が復帰する．
5. 対象になる拡張アプリの窓を表示し，`quit_with_apps_close_browsers` を確認する．「留まる」と許可を別々に試す．
   許可した場合はプロセスと空のホストが残るかを記録し，新しい窓を開いて操作する．アプリの窓を閉じてから終了を再試行する．
   利用できなかった入口は未検証として記録する．

### Chrome Appの窓を表示したまま終了を承認する

使い捨てVMのロックを解除し，`screen-quit-emptyhost+oslog`を実行する．
`engine/ararat/test_extensions/keep`を`$HOME/fixtures/test_extensions/keep`に置く．
一時ホーム，未作成のプロファイルとDB，モックキーチェーンを使い，
`--ararat-screen=quit --ararat-empty-host-check --load-extension="$HOME/fixtures/test_extensions/keep"`を指定する．
起動前にOSLogの収集を開始し，105秒でタイムアウトした場合も標準出力，標準エラー，OSLogを残す．

別の一時ディレクトリで`screen-quit-emptyhost-allempty+oslog`も実行する．
同じ引数に`--ararat-empty-host-variant=all-empty`を1つ追加する．
この検査ではAをキーウィンドウにして両窓の選択処理が終わるのを待ち，AとBの読み込み済みのタブを閉じる．
Aがキーウィンドウで，両窓が空で選択の予約がなく，全プロファイルのBrowser数が0の状態が1秒続くと⌘Qを送る．
Aが再びキーウィンドウになると再読込を予約する場合がある．Aがキーウィンドウでなくなるか，選択の予約を検出すると，待ち時間を計り直す．
`emptying_state`と`cmd_q`で各窓の`pending`を確認する．
待機中に検査がAを前面に戻すことはない．最初の`discard`に含まれないlive IDが待機中に現れると，Browser数が0の時点を観測できなくても`reload_raced`で失敗する．
Browser数が0になってから終了を承認するまでにBrowserが再び現れた場合も`reload_raced`で失敗する．
確認パネルが閉じる際にもAがキーウィンドウに戻りうる．標準エラー出力の`select-origin`，`select cancel before dispatch`，`open-result`を照合する．取り消された予約だけではBrowserが再び現れたとは判断できない．
`cmd_q`と`accepted`で`browsers=0`であることを確認する．
`cmd_q.candidates`にはタブを閉じた後に残ったTodayの行のIDを記録する．新しい窓Cで選ぶ`select.item`がこの中にあることを確認する．

両検査とも，`.out`の`cmd_q.hosts`と`select.hosts`，`selection.hosts`を比較する．
各窓について窓ID，Browserの有無，タブのlive IDと項目ID，選択中とアクティブな項目，キーウィンドウかどうか，終了処理の状態を記録する．
Cの`item`，`liveTab`，`liveWindow`，`storeSelected`を各窓のタブと照合し，ストアが閉じた窓を参照しているか調べる．

両窓を空にする検査では，`emptying.hosts`に初期状態，`discard`に各タブの閉鎖要求を記録する．
検査が窓の状態やBrowser数の変化を検出すると`emptying_state`を出力する．数が同じでもlive IDが変われば別のタブである．
時刻，窓ID，コマンドIDを`.err`の`ararat-trace: empty-host`と照合する．
`transaction-selection`のコマンドと`close-successor open`，`select-origin`，`execute`を比較してタブを開いた処理を特定する．診断結果は合否判定に使わない．

Araratを前面に置く．両検査とも通常窓A，Bと「Ararat Keep 158」を表示して⌘Qを送る．
`cmd_q`と`accepted`で`normal`が同じ2枚のIDを含み，`keep=true`であることを確認する．
`accepted`のepochより後に，同じPIDのOSLog（`net.iodine2.ararat`，`lifecycle`）に`quit_with_apps_close_browsers`が必要である．
起動コマンドが先に終了しても，承認の3秒後と30秒後に外部からPID，開始時刻，状態，実行ファイルを照合し，同じプロセスの生存を確認する．
両方の`sample`で`timely=true`，`keep=true`，`normal=[]`を確認する．欠測や遅延があればその時点の表示は未確認とする．

両窓を空にする検査では，観測後またはエンジン終了時に同じプロセスのlifecycleを読む．
対象の分岐を確認できれば`branch_reached`，別の結果を示す`quit_termination_accepted`か`quit_downloads_cancelled`を確認できれば`branch_not_reached`を記録する．
欠測，矛盾，読み出し失敗は`branch_unverified`となる．エンジン終了だけでは分岐を判定できない．外部ログとも照合し，外部の証拠がなければ未確認とする．

検査は両時点の観測後にSQLiteから窓のIDを読む．読み出す前に毎回ストアをフラッシュする．
`kept_after_quit`にはA，Bだけが残る．検査は⌘NのkeyDownをアプリ内で合成し，`NSApp.mainMenu.performKeyEquivalent`に渡す．
`cmd_n.app_active`を読み，`handled=true`で別のIDの窓Cがキーウィンドウになることを確認する．メニューが処理を受け付けても窓の準備が間に合わなければ`new_window_timeout`になる．
検査はCのサイドバーで別のタブを選び，⌘TのkeyDownを合成して`NSApp.sendEvent`に渡す．どちらもHIDへの送信は行わない．
指定したページが表示されて`selection.responded=true`となり，新規タブのバーが開いて`command.responded=true`かつ`key=true`となることを確認する．URLは確定しない．
`kept_with_new_window`にはA，B，Cがあり，Cを個別に閉じた後の`kept_after_close`にはA，Bだけが残る．

合格には`complete`，`ok=true`，終了コード0と上記の外部記録が必要である．
準備開始から35秒後に通常窓2枚が準備できてKeepだけがなければ終了コード3（`keep_missing`），検査失敗は1となる．
最後の段階と理由を読み，検査環境の問題と製品の不具合を区別する．「留まる」と再終了は別に検査する．

### 終了の取消と個別閉鎖を5回の起動で検査する

使い捨て VM の英語のデスクトップで，ログイン中のユーザーとして次のコマンドを実行する．
同じエンジンに今回の Swift を組み込んだ署名済みのアプリを `~/Ararat.app` に置く．
`jq` と通常の `TMPDIR` が必要である．ポリシーで `chrome://quit` を禁止せず，検査中は窓を操作しない．
各回でプロファイルとデータベースを分け，表示されたディレクトリの各 `result.out` と `stderr` を回収する．

```bash
set -eu
app="$HOME/Ararat.app/Contents/MacOS/Ararat"
run=$(mktemp -d "${TMPDIR%/}/closingall.XXXXXX")
echo "$run"
failed=0
for mode in command reusespace reusewindow recovery overlap; do
  d="$run/$mode"
  mkdir -p "$d/home"
  CFFIXED_USER_HOME="$d/home" "$app" --ararat-screen=downloads \
    --ararat-closing-all="$mode" --disable-features=SystemNotifications \
    --use-mock-keychain --user-data-dir="$d/profile" --ararat-db="$d/workspace.sqlite" \
    >"$d/result.out" 2>"$d/stderr" &
  pid=$!
  wait "$pid" || failed=1
  jq -se --arg mode "$mode" --argjson pid "$pid" \
    'length == 1 and (.[0] | .case == $mode and .pid == $pid and .ok == true and .exit == 0)' "$d/result.out" || failed=1
done
test "$failed" = 0
```

各回とも終了コードは0で，`jq` が true を返す．`overlap` を除く4件は同じプロファイルの窓 A，B から
ループバックのダウンロードを各1件開始し，2件とも一時停止する．「Continue Downloading」を押した後も2件が終了を妨げる．
`wait_A` と `wait_B` の `events` はともに `[true,false]`，`trying_to_quit`，`closing_all`，`closing` はすべて false である．
`lifecycle` は終了要求直前から片付け前までの自プロセスのログである．`origin=engineAttemptExit` に続く
`quit_downloads_cancelled` が必要で，ログを取得できない場合も失敗する．成功時は検査の最後に2件を取り消す．

- `command` はコマンドバーの新規タブで `chrome://quit` を確定する．
  `tabs_modal` では A が唯一の追加行を選択する．保存 URL は `chrome://quit` で，item と live ID は A の実タブと一致する．この時点では保存行の所有窓と実タブの URL は空でもよい．
  `tabs_3s` では A が同じ item と live ID の Downloads を選択し，画面と保存済みの選択が一致する．両窓で Downloads は1件だけである．
  元の保存行は ID と URL を含めて変わらず，`chrome://downloads` の行だけが1件増える．B は `default` で元の選択とアクティブなタブを保つ．
  各タブの item，live ID，所有窓は保存行と一致する．空の URL のタブ，終了 URL の行とタブはいずれも0件である．既存の休眠行に live ID は不要である．
  `quit_reached` が true でも，`command_issue` に `missing modal quit tab`（確認中の証拠不足），`command item changed`（item の変更），`command live changed`（live ID の変更）のいずれかがあれば失敗である．
- `reusespace` は A，`reusewindow` は B の `closing-downloads` に Downloads を開く．両窓で `default` の通常ページに戻り，A で `command` と同じ操作を行う．
  `reuse_ready` と `reuse_owner_preserved` は true になる．取消の3秒後には元の所有窓が最前面のキー窓になり，`reuse_item` が選択されてアクティブになる．
  `tabs_3s_reuse` の `space` と `stored_space` はともに `closing-downloads`，両窓のプロファイルは Default，`focus_ok` は true である．
  所有窓を確認するのは5回の記録時点に限る．3秒後には `other_ok` も true になる．もう一方の窓（`reusespace` では B，`reusewindow` では A）は `default` を表示する．保存済みの選択，スナップショットの選択，アクティブなタブはいずれも元の通常ページを指す．
  実タブ3件の ID，所有窓，URL は変わらず，休眠行は休眠したままで，保存行の増減はない．
- `recovery` は `checkNavigate` の `current` で Chromium の `Navigate` を呼ぶ．前後でタブの件数と ID が一致し，終了 URL の行は0件になる．両窓で別のタブを開いて元のタブを選び，画面と保存済みの選択を照合する．コマンドバーの Quit で再試行すると `appkit_terminate`，`quit_downloads_cancelled` が続き，`retry_A` と `retry_B` の通知列は空になる．B を閉じると `kept_after` には A だけが残る．
- `overlap` では A の beforeunload の確認を特定してから B も閉じ始め，A で Cancel を押す．両窓に `[false]` が届き，B だけが閉鎖中で，B の確認が表示されていることを確かめる．A が引き継ぎ先の条件を満たすよう，A の保存済みの選択を B のタブに合わせる．B で Leave を押すと，A に移ったタブの `transferred_live` が `source_live` と一致し，窓の記録は A だけになる．

検査は実際の URL を記録するため，上記の使い捨てプロファイルだけを使う．
`command`，`reusespace`，`reusewindow` は要求前の `tabs_baseline`，ボタンを押す前の `tabs_modal`，取消直後の `tabs_immediate` を記録する．
ボタンを押し始めた時刻が `continued_at > 0` を満たす場合だけ，その1秒後と3秒後に `tabs_1s` と `tabs_3s` を記録し，後者で `tab_records_ok` と `native_ok` を判定する．
単調時計の `at` 順に `added` と `removed` を調べ，item ごとの `core` と窓ごとの `native` で URL と分類を照合する．
`native_only` は保存行のない live ID を示す．`matched` は ID と所有窓の一致を示す．URL は別に確認する．
`unmapped` は未読み込みの行でも生じる．`tabs_3s` では全保存行が `matched` か `unmapped` である必要がある．既存行でも `missing_native` や `mismatch` は失敗とする．

検査は最初の終了要求の直前に固有の `lifecycle_marker` をログに出力する．再試行も含め，この開始行に続くイベントをログの順に判定する．開始行がなければ失敗する．
`lifecycle_started` は開始行を出力する直前の UTC 時刻である．`lifecycle_entries` には自プロセスの lifecycle ログの時刻と本文を絞り込み前の順に記録する．
最後に読み取った全項目の件数は `lifecycle_entry_count`，先頭の時刻は `lifecycle_first` で確認する．
ログが不足した場合は watchdog の出力でも `lifecycle`，`lifecycle_missing`，`lifecycle_reads`，`lifecycle_reading`，`wait_answers` を確認する．
`overlap` では B の Leave を押す直前に A で B のタブを選ぶ．選択の返り値 `selection_result` と，読み戻した `transfer_before` の `selected`，`snapshot_selected` がすべて `source_item` に一致することを求める．
A はそのタブのスペースを表示し，閉鎖中でなく，B が引き続き `source_live` を所有している必要がある．
`overlap` は B が閉じた時点で保留していたキー窓の選択があれば再実行し，直後の状態を `transfer_after_replay` に記録する．`transfer_before`，`transfer_at_close`，`transfer_after` を比較する．
`a_has_live` は A に同じ item と live ID の組があることを示す．`store_live_window` は A と一致する必要がある．
B の閉鎖時に A の選択が元のタブに戻っていてもよい．引き継ぎが完了しない場合，閉鎖時に A の選択が変わり，かつ所有窓がなければ，`transfer_issue` に `selection_changed_and_unowned_at_close` を記録する．
それ以外は A に実タブがなければ `live_missing_in_A`，所有窓が異なれば `owner_mismatch` を記録する．引き継ぎが完了するとこの項目は消える．

各確認の親窓の有無は `has_parent_A` と `has_parent_B` で確認する．検査は親窓と Leave，Cancel（Esc）で確認の窓を識別する．親のない確認では B を閉じ始める前に A の確認を特定する．A の Cancel を押す前に B の確認が出た場合も `alert_A` と `alert_B` を区別し，`early_B` に記録する．

失敗時は `step` と `wait` を stderr の最後の `ararat-trace: closing-all` と照合する．
`ready` の `is_key`，`app_active`，`key_window` はフォーカスの状態を示す．検査は A がキー窓になるまでアプリと A を再度アクティブにする．
`rows_nil` が true なら読み取りに失敗した．`rows_nil` が false で `urls_nil` が true なら item の形式に誤りがある．
検査の初期化後は watchdog も最後の `step` と `attempts` を出力する．
起動後の秒数で `tick_started` が `tick_finished` を上回る場合，記録時点で最後の tick はまだ戻っていない．
検査は同じ単調時計で操作の開始と終了，watchdog が記録を取得した時刻を測る．
`action_started` が `action_finished` を上回れば，`action` が示す操作はまだ戻っていない．
操作が入れ子になると，内側の操作が戻るまでその操作を記録する．モーダル表示中も tick は進み得る．
`watchdog_at` と `tick_finished` の差が，最後に tick が戻ってからの経過秒数である．

引き継ぎ処理自体の保留，Browser がない場合の `g_ararat_reopen`，確認中の再入，IDC_EXIT，拡張アプリ窓は未検証である．
既存の Chromium テスト `WaitForDownloadsCancelsOnlyAnAnnouncedQuit` は両方の待機経路に共通する NO を代用する．
