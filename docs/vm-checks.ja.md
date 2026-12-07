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

## リンクPeek

準備済みのゲストコンソールから，新規の一時パスを `--user-data-dir` と `--ararat-db` に指定し，
`--use-mock-keychain` と `--ararat-screen=peek` を付けて起動する．
会議リンクは `--host-resolver-rules="MAP meet.google.com ~NOTFOUND"` を付けて外部への通信を防ぎ，
フォアグラウンドタブが要求したURLを検査する．ほかのHTTPページは `127.0.0.1` と `localhost` で配信する．
ダウンロード先にはChromiumプロファイル内の一時ディレクトリを使う．

C1と `--ararat-compositor=c2` でそれぞれ実行し，C1では分割ペイン，C2では単一ペインを確認する．
ゲストで「視差効果を減らす」を有効にすると，開くときのアニメーションも検査する．
結果には `_blank`，Shift＋`_blank`，Enter，会議リンク，コンテキストメニュー，通常タブのリンク，
修飾キー付きのリンク，設定をオフにした状態での遷移を含む．リダイレクト，スクリプトによるクリックとポップアップ，
ダウンロード，`window.close()`，beforeunloadの取消と確定，フルスクリーン内のPeek，
Little Window内のShiftクリックも試す．最初のShiftクリックでは，Peek内の読み込み完了と入力後のタイトル変更を待ち，
昇格後も同じライブページがタブストリップに1つあることを確認する．読み込み中の昇格も含めて，
元タブを閉じた後の昇格取り消し，フォームとスクロールの保持，元ページのフォーカス，
元タブのアーカイブ，通常とプライベートの履歴を確認する．Peekを開いたままウィンドウをリサイズし，
カード外側のベールをクリックしても元ページに入力が届かないことを確認する．浮動サイドバー，コマンドバー，Find，
JavaScriptのアラート，権限確認がPeekの手前に来ることを検査する．権限確認はEscで閉じる．
C1では，ベールが分割した両方のペインを覆うことも確認する．

`focus_waits` は各フォーカス待ちの開始時と終了時の状態を記録する．
`focus_at_timeout` は待機がタイムアウトした時点の状態を記録する．いずれもキーウィンドウの有無を
`key_window`，AppKitのファーストレスポンダーのクラスを `first_responder`，対象タブの
ネイティブページビューかその子孫がファーストレスポンダーかを `renderer_view_focused` に記録する．
入力欄，Enter，`_blank`，同一サイト遷移の試験ページは，タイトルを介して `document_has_focus` と
`active_element_is_source` を個別に返す．描画後の試験ページのタイトルを確認してからクリックする．
`mouse_down_target` はDOMの `mousedown` を最後に受け取った要素を記録する．観測値を取得できない項目はJSONのnullとする．
キーウィンドウ待ちのタイムアウトには，共通の `window_focus_at_failure` と `post_event_access` も含まれる．

`blank_routes` と `same_site_route` には，描画済みの元ページとクリックを受けたネイティブビュー，試験ページからのクリックと遷移先の通信，
元タブとアクティブタブ，新しいタブやウィンドウ，PeekのURLと初回描画の状態を記録する．
`resize_trace` には，指定したウィンドウの矩形，リサイズ前後の各ビューの矩形とネイティブのヒット判定，
クリックを受けたDOM要素を記録する．読み込み中の昇格では「Open as Tab」を2回実行し，
遷移先のライブタブとTodayに保存された行がそれぞれ1つであることを確認する．

C1の `inactive_pinned_split_click` には，ピン留めした分割の非アクティブなペインで
別サイトへのリンクを最初にクリックしたとき，Peekが開くかペイン内で遷移するかを記録する．
この結果はチェックの合否に含めない．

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
