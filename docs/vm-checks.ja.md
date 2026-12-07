# VMチェックのローカルネットワーク権限

`ararat-test` では、Araratのローカルネットワーク確認ダイアログにVMランナーが「許可しない」と回答する。
ブラウザのテストフィクスチャはループバックとdata URLを使う。
バンドルIDと署名証明書が同じでも、実行ファイルが変わるとmacOSが再度確認することがある。

## テスト用ベースイメージの初回設定

1. ホストで `bash macos/scripts/build-vm-local-network-helper.sh OUTPUT_DIR -` を実行し、アドホック署名付きのヘルパーをビルドする。
   バンドルをゲストにコピーし、`ararat-test-sign` で再署名してから `/Applications/Ararat VM Local Network Setup.app` に配置する。
   ゲートはヘルパーのバンドルIDと署名証明書を照合する。
   新しいベースイメージで `ararat-test-sign` 証明書を作り直した場合は、`macos/scripts/vm-local-network-setup.sh` に固定したリーフ証明書のハッシュを更新する。
2. ゲストのVNCコンソールで通常のテストユーザーとしてログインする。
   「システム設定」→「プライバシーとセキュリティ」→「アクセシビリティ」で、**＋** からヘルパーを追加し、スイッチをオンにする。
3. 「システム設定」→「プライバシーとセキュリティ」→「画面収録とシステムオーディオ録音」で、`ararat-test-sign` で署名した開発用バンドル（`net.iodine2.ararat`）を追加し、スイッチをオンにする。
   `vm-run-in-console.sh` から起動したランナーの画面収録には、この許可が必要である。
   設定済みのゲストディスクを保存し、以後のテストでも両方の署名IDを維持する。
4. テストユーザーの画面ロックを無効にする。`ararat-test` で `vm-local-network-setup.sh` を `vm-run-in-console.sh` と同じディレクトリに置き、`lume` として `bash vm-local-network-setup.sh --prepare-console` を実行する。
   コマンドはスクリーンセーバーを無効にし、スクリーンセーバーと画面ロックがともに無効であることを確認する。

## チェックの実行

VMスイートの前に，ホストで画面更新を確認する．`--` の後にホスト側ランナーとその引数を渡すと，事前確認に通った場合だけランナーを起動する．

```sh
uv run --script macos/scripts/vm-display-preflight.py -- /bin/zsh RUNNER [ARGS...]
```

事前確認は `ararat-test` の起動時刻を記録し，`lume` がアクティブなコンソールにログインしていることを確認する．署名済みヘルパーは，コンソールの準備前と一時ウィンドウが赤から青に切り替わった後に，アラートを確認する．ホストはフレームを取得するたびにVNCに接続し，両方の色を順に検出する．SSHが応答していても，画面が更新されなければスイートを中止する．ホストからの取得に画面収録の許可は必要ない．`--self-test` でゲストを使わずにフレームの判定と失敗時の報告を検証できる．

`guest-u16matrix.sh` が開発用バンドル（`net.iodine2.ararat`）を配置し、`ararat-test-sign` で署名する。
`vm-run-in-console.sh` は `vm-local-network-setup.sh` と同じディレクトリに配置する。
SSH から各ランナーを起動するときは `bash vm-run-in-console.sh TIMEOUT_SECONDS /bin/zsh RUNNER [ARGS...]` を使う。
一時 LaunchAgent がコンソールセッションでランナーを起動し、出力と終了コードを返す。この経路では、ランナーの画面収録は SSH のプロセスツリーの外で実行される。

`guest-u16matrix.sh` と `guest-exitchecks.sh` は、チェックの開始前に、ステージにある `vm-local-network-setup.sh` を毎回実行する。
ヘルパーは一時プロファイルと一時ワークスペース、モックキーチェーンを使ってAraratを起動し、ゲストのゲートウェイを指すURLを開く。
確認を終えると、セットアップ用プロセスを終了する。

署名済みのヘルパーが、ゲートの開始時とプローブの終了後に画面上のウィンドウを調べる。
ゲートも同じスクリプトを使い、コンソールセッションの LaunchServices 経由でヘルパーを起動する。`osascript` や `open` を SSH 配下で動かすと、`sshd-session` の画面アクセスを確認するダイアログが出ることがある。
既存のゲストを更新する場合は、手順 1 に従ってヘルパーを作り直し、再配置する。

ゲートは `lume` がコンソールにログインしていることを確認する。
`UserNotificationCenter`、`CoreServicesUIAgent`、Command Line Tools インストーラのウィンドウが画面上にあれば、スイートを中止する。
ゲートは所有プロセスとウィンドウタイトルを報告する。macOS からタイトルを取得できないときは `unavailable` と表示する。
再実行するには、ゲストのコンソールでアラートを閉じる。各ケースの前後で画面だけを確認するには、ゲストのコンソールかSSHから `lume` として `bash vm-local-network-setup.sh --check-alerts` を実行する。

セットアップ用のプローブと VM のチェックには `--disable-features=SystemNotifications` を渡し、Chromium のネイティブ通知のセットアップを止める。

画面を確認した後、ゲートは配置したバンドルの主実行ファイルからMach-O UUIDを取得する。有効な記録があるUUIDには新たなプローブを実行しない。
未記録のUUIDは、今回の実行で次のいずれかを確認できれば通過する。

1. ヘルパーがAraratの英語版ローカルネットワーク確認ダイアログで **Don't Allow** を押し、ダイアログが閉じる。
2. `nehelper` が `net.iodine2.ararat` のUUIDを受け取り、同じスレッドで保存済みの拒否を適用したことをライブログで確認できる。
3. 今回の起動用に選んだポートへのSYNに対し、ゲストのゲートウェイから対応するTCP SYN-ACKまたはRST-ACKが返る。
   ヘルパーの結果はダイアログなしであり、ライブログの開始マーカーから終了マーカーまでにもAraratのダイアログを表示した記録がない。

3番目の条件では、ゲストのIPv4デフォルトルートのインターフェースを `tcpdump` で監視する。
Lumeの既定のテストアカウントでは、VMランナーと同じく `sudo -S` を使う。
パケットを取得できない場合は、最初の2条件で判定する。ダイアログを検知して応答を確認できなかった場合は失敗する。
未記録のUUIDについて今回の証拠を確認できない場合や、記録を読み取れない場合、形式が不正な場合、コンソールユーザー以外が記録を所有している場合は、エラーを表示して終了する。
記録ディレクトリもコンソールユーザーが所有し、グループとその他のユーザーに書き込み権限がないことを確認する。

2026年12月4日、`ararat-test` でChromium 158の `out/Dev` ビルドによるプローブにゲートウェイからTCP RSTが返った。
このプローブにローカルネットワークのプライバシー制御は介在せず、取得したログにはAraratに対応する `nehelper` のイベントも確認ダイアログもなかった。
この挙動の原因は未解明である。

macOS 26.4の `ararat-test` では、保存済みの拒否のログで一度通過したビルドを再実行すると、
UUIDキャッシュにヒットして拒否のログが出なかった。ゲスト再起動後の初回実行でも、新しい証拠は得られなかった。
ゲートは通過条件を確認したUUIDごとに、ゲストユーザーの `~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/` に記録を保存する。
この場所なら `/Library/Preferences/` 以下にある `nehelper` のシステムUUIDキャッシュと同じゲストディスクに保存でき、コンソールユーザーの権限で書き込める。
クリーンイメージからゲストを作り直すと、両方が失われる。

記録の1行目にはUUID、2行目には通過の証拠が入る。ログから手動で復旧した記録では、3行目に `Source: /absolute/guest/path` の形式で保存済みログのゲスト内の絶対パスを書く。
パスの後ろには、空白を1つ挟んで括弧書きの注記を加えられる。復旧した記録を使う間は、指定したパスに読み取り可能なログファイルを置く。

ゲストで個別に確認するには、`lume` として `bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app` を実行する。

ゲストでAraratのローカルネットワーク設定を変更した場合は、`rm -rf ~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate` でゲートの記録を消去する。次回のチェックでは新しい証拠が必要になる。
LANへのアクセスを許可する場合は、Araratのスイッチを入れる。macOS 26.4で未回答の状態に戻すには、
回答前のゲストのスナップショットに戻すか、新しいゲストユーザーを使う。macOS 27.2以降では、
ローカルネットワーク設定から該当するアプリの項目を削除する。
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

キーウィンドウ待ちがタイムアウトしたときは、macOSから取得できた別アプリのウィンドウ名と所有者を
`window_focus_at_failure` に記録する。Araratが前面にいればキーウィンドウの有無を記録する。
`post_event_access` は、macOSがHIDイベントの送信を許可しているかを示す。
HIDイベントを送信する直前に記録する。キーウィンドウ待ちが送信前にタイムアウトした場合も記録する。

### フルVMゲートの通過条件

フルVMゲートの通過には `0 missing` が必要である．以下の隔離措置で許容する失敗を除き，適用対象のチェックはすべて通過しなければならない．

2026年12月7日から，低速と高速の2本指ホイール操作を検証する `screen-space-wheel-motion-slow` と `screen-space-wheel-motion-quick` を，すべてのフルVMゲートで隔離対象として実行する．
失敗を許容するのは `no_jump` と，報告専用の表示フレームのキャプチャのみである．どちらかのケースでほかの条件が一つでも失敗すれば，ゲートは不合格となる．
ディスプレイリンクを使う両ケースがdevelopでそれぞれ10回連続で通過したら，この段落を削除する．

ホイールチェックは，スプリングの位置を **presentation-layer approximation**（プレゼンテーションレイヤーによる近似）として報告する．
ウィンドウの `CADisplayLink` の時刻からリフレッシュ間隔を求め，Core Animationのプレゼンテーションレイヤーから位置を採取する．
ジャンプの上限は，採取したフレームの間隔に対するスプリングの予測変位から求める．
スプリング開始直後のリフレッシュ枠で移動を確認し，採取漏れとヒッチの疑いは個別に報告する．
ScreenCaptureKitは報告専用であり，タイミングの計測時は `--ararat-wheel-skip-drawn-capture` で省略できる．

模擬Touch ID（`screen-passwords-touch-id`）にはdev-checkエンジンが必要である．リリースエンジンでは `engine-inapplicable` と報告し，失敗件数から除外する．

## タブ切替時のフォーカス

`screen-keyboard`では，選択中のタブを閉じた直後に，次に選択されたタブのレンダラーがフォーカスを得ることを確認する．フォーカスを確認してから全画面表示を要求する．
`screen-split-focus`では，サイドバーでの切替後と，切替中にキー入力を受けていたコマンドパネルを閉じた後に，選択したペインへ入力が届くことを確認する．

手動検査では，`autofocus`付きの入力欄を持つページを2枚開く．タブを切り替え，ページをクリックせずに入力する．最初のタブに戻り，そのページの入力欄で入力を再開できることを確かめる．プライベートウィンドウでも同じ操作を行う．Little Windowでは，`autofocus`付きの入力欄を持つページを開き，表示後すぐに入力できることを確認する．

Findバーにフォーカスがある状態で選択タブを切り替え，入力が検索語に反映されることを確かめる．コマンドバーと，サイドバーのURLボタンから開くURL編集モードでも同じ操作を行う．いずれも編集欄を開いたまま切り替え，次のキー入力がその欄に届くことを確認する．パネルを閉じた後は，選択中のページに入力が届くことを確かめる．

## 実際のダイアログへの応答の検証

2026年12月3日、既存の `ararat-test` ゲスト（macOS 26.4）で、`nehelper` が署名済みの開発用バンドルに対してローカルネットワーク確認ダイアログを表示した。
ヘルパーが **Don't Allow** を押すとダイアログが閉じ、ゲートは終了コード0を返した。
この実行を、実際のダイアログに対するヘルパーの応答の検証結果とする。ログの時刻はUTCである。

```text
2026-12-03 04:55:41.564 I  nehelper[227:5a1e] [com.apple.networkextension:] Showing local network alert for net.iodine2.ararat even though not in the foreground
Local Network gate passed: helper chose Don’t Allow.
```

現在のゲストでは、新しいUUIDに保存済みの拒否を適用した例と、別の新しいUUIDにダイアログを表示した例がある。
設計担当は上記の応答記録を検証結果として採用し、新規ゲストでの試験を省略した。
ヘルパーが応答した直後に同じビルドでゲートを再実行する挙動は未確認である。

## Safe Storageの起動時検査

使い捨ての`ararat-test` VMに検査対象のアプリを配置する。ロックを解除したGUIセッションで、バンドル内の実行ファイルを指定して次を実行する。

```sh
bash macos/scripts/check-safe-storage.sh ~/ararat-app/Ararat.app/Contents/MacOS/Ararat --alert
```

モックのキーチェーンを使って永続Cookieとパスワードを保存し、SQLiteの両方の行に暗号文が入ったことを検査する。同じ一時プロファイルでキーチェーンへのアクセス取り消しを模擬し、終了コードが44で、暗号文が前と一致することを検査する。拒否後もプロファイルが開いた場合は、失敗を報告する前に両方のストアを読み出す。これにより、暗号文の比較でCookie行の削除を検出できる。最後の起動で両方を読み出し、保存時の値と比較する。検査が表示するのは比較結果だけである。

`--alert`を指定すると、もう一度取り消しを模擬し、製品と同じアラートを表示する。**Retry**を押し、新しい起動の試行でアラートが再び表示されることを確かめる。次に**Esc**で**Quit**を実行し、ブラウザウィンドウが開かずに正常終了することを確かめる。この検査中、モックは毎回アクセスを拒否する。自動実行では`--alert`を省く。

## Previewの通知表示

ビルド済みバンドルに対し，`uv run --script macos/scripts/check-bundle-branding.py <Ararat.app> <Chromium out/Ararat>`を実行する．表示名，アイコンの内容，ローカライズ済みの権限説明と，英語・日本語のlocale packにある対象のリソースIDを確認する．

初回起動を調べるときは，`ararat-test`で未使用のGUIアカウントか，新しいbundle IDを割り当ててアドホック署名した検査用コピーを使う．通知センターがアプリ名とアイコンを取得できるよう，コピーは起動前にLaunchServicesに登録する．プロファイルとワークスペースには別々の一時パスを指定し，`--use-mock-keychain`を渡す．`SystemNotifications`は有効にする．`log stream --level info --predicate 'process == "usernoted"'`で記録し，`bash macos/scripts/check-notification-permission-log.sh <ログ> <検査用bundle ID>`を実行する．Araratの名前とアイコンが付いた許可バナー1件を撮影し，許可を与えずに閉じる．
