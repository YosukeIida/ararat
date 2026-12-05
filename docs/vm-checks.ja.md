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

ランナーの`guest-u16matrix.sh`と`guest-exitchecks.sh`はこのrepoになく，`~/.config/herdr-agent-team/ararat/design/vm/`に置いている．各ランナーは，`vm-local-network-setup.sh`と同じディレクトリに配置した`vm-run-in-console.sh`を通してSSHから起動する．`osascript`や`open`をSSH配下で動かすと，`sshd-session`の画面アクセスを確認するダイアログが出ることがあるためである．既存のゲストを更新する場合は，手順1に従ってヘルパーを作り直し，再配置する．ゲートがシステムのアラートで止まったときは，ゲストのコンソールでアラートを閉じてから再実行する．ヘルパーが実際のダイアログに応答した直後に，同じビルドでゲートを再実行する挙動は未確認である．

ゲートは通過条件を確認した主実行ファイルのUUIDごとに，ゲストユーザーの`~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/`に記録を保存する．この場所は`nehelper`のUUIDキャッシュと同じゲストディスクにあり，クリーンイメージからゲストを作り直すと両方が失われる．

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
