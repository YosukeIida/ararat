# VMチェックのローカルネットワーク権限

`ararat-test` ゲストでは、署名済みビルドを配置するたびにローカルネットワークの確認ダイアログにあらかじめ回答しておく。
バンドルIDと署名証明書が同じでも、実行ファイルが変わるとmacOSが再度確認することがある。
ブラウザのテストフィクスチャはループバックとdata URLを使うため、「許可しない」を選ぶ。

1. セットアップとチェックは、同じゲストユーザーと同じ署名済みバンドルで実行する。
   開発用バンドルのIDは `net.iodine2.ararat`。ゲストの `guest-u16matrix.sh` がバンドルを配置し、`ararat-test-sign` で署名する。
2. CDHashが未登録の場合、`guest-u16matrix.sh` と `guest-exitchecks.sh` はチェックを開始せず、セットアップコマンドを表示する。
   ゲストのGUIセッションで、表示されたコマンドを実行する。
   実行例は `bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app`。
   スクリプトは一時プロファイル、一時ワークスペース、モックキーチェーンを使い、LaunchServices経由でAraratを起動してゲストのゲートウェイを指すURLを開く。
3. macOSが確認ダイアログを出したら「許可しない」を選ぶ。「システム設定」→「プライバシーとセキュリティ」→「ローカルネットワーク」でAraratのスイッチがオフであることを確認する。
   セットアップに使ったAraratを終了し、ターミナルの入力欄で `denied` と入力する。
   スクリプトはCDHashを `~/Library/Application Support/Ararat VM Checks/Local Network/` 以下に記録する。
   同じビルドと新しい一時データでチェックを再実行する。

LANへのアクセスを許可する場合は、Araratのスイッチを入れる。macOS 26.4で未回答の状態に戻すには、
回答前のゲストのスナップショットに戻すか、新しいゲストユーザーを使う。macOS 27.2以降では、
ローカルネットワーク設定から該当するアプリの項目を削除する。
権限の設定を変更または初期化したときは、該当するCDHashの記録を削除する。次回実行時にセットアップが必要になる。
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

キーウィンドウ待ちがタイムアウトしたときは、macOSから取得できた別アプリのウィンドウ名と所有者を
`window_focus_at_failure` に記録する。Araratが前面にいればキーウィンドウの有無を記録する。
`post_event_access` は、macOSがHIDイベントの送信を許可しているかを示す。
HIDイベントを送信する直前に記録する。キーウィンドウ待ちが送信前にタイムアウトした場合も記録する。
