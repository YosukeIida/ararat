# VMチェックのローカルネットワーク権限

`ararat-test` では、Araratのローカルネットワーク確認ダイアログにVMランナーが「許可しない」と回答する。
ブラウザのテストフィクスチャはループバックとdata URLを使う。
バンドルIDと署名証明書が同じでも、実行ファイルが変わるとmacOSが再度確認することがある。

## テスト用ベースイメージの初回設定

1. ホストで `bash macos/scripts/build-vm-local-network-helper.sh OUTPUT_DIR SIGNING_IDENTITY` を実行し、固定のコード署名IDでヘルパーに署名する。
   `-` を指定してビルドし、インストール前にゲストの `ararat-test-sign` で再署名してもよい。
   生成したバンドルをテスト用ベースイメージの `/Applications/Ararat VM Local Network Setup.app` に配置する。
2. ゲストのVNCコンソールで通常のテストユーザーとしてログインする。
   「システム設定」→「プライバシーとセキュリティ」→「アクセシビリティ」で、**＋** からヘルパーを追加し、スイッチをオンにする。
   設定済みのゲストディスクを保存し、以後のテストでも同じヘルパーと署名IDを使う。

## チェックの実行

`guest-u16matrix.sh` が開発用バンドル（`net.iodine2.ararat`）を配置し、`ararat-test-sign` で署名する。
CDHashが未登録の場合、同じランナーがゲストのGUIセッションで `vm-local-network-setup.sh` を実行する。
ヘルパーは一時プロファイルと一時ワークスペース、モックキーチェーンを使ってAraratを起動し、ゲストのゲートウェイを指すURLを開く。
Araratの英語版ローカルネットワーク確認ダイアログで **Don't Allow** を押し、セットアップ用プロセスを終了する。
その後、スクリプトはCDHashを `~/Library/Application Support/Ararat VM Checks/Local Network/` 以下に記録する。

`guest-u16matrix.sh` と `guest-exitchecks.sh` は、ステージに `vm-local-network-check.sh` があり、CDHashが記録済みの場合にチェックを開始する。
セットアップが失敗した場合は、表示された問題を解消してゲストのGUIセッションから再試行する。
macOSが、新しいCDHashに対して保存済みの拒否を適用する場合がある。
ダイアログが出なければ、セットアップは新しいCDHashを記録せずに終了する。
未回答のビルドを個別にセットアップするには、`bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app` を実行する。

LANへのアクセスを許可する場合は、Araratのスイッチを入れる。macOS 26.4で未回答の状態に戻すには、
回答前のゲストのスナップショットに戻すか、新しいゲストユーザーを使う。macOS 27.2以降では、
ローカルネットワーク設定から該当するアプリの項目を削除する。
権限の設定を変更または初期化したときは、該当するCDHashの記録を削除する。次回実行時にセットアップが必要になる。
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

キーウィンドウ待ちがタイムアウトしたときは、macOSから取得できた別アプリのウィンドウ名と所有者を
`window_focus_at_failure` に記録する。Araratが前面にいればキーウィンドウの有無を記録する。
`post_event_access` は、macOSがHIDイベントの送信を許可しているかを示す。
HIDイベントを送信する直前に記録する。キーウィンドウ待ちが送信前にタイムアウトした場合も記録する。
