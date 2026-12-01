# VM チェックのローカルネットワーク権限

`ararat-test` ゲストでは署名済みビルドを配置するたびにローカルネットワーク権限を確認する。
バンドル ID と署名証明書が同じでも、実行ファイルが変わると macOS が再度確認することがある。
ブラウザのテストフィクスチャはループバックと data URL を使うため、「許可しない」を選ぶ。

1. ランナーと同じログインユーザー、バンドル ID、署名を使う。開発用バンドルの ID は
   `net.iodine2.ararat`。ゲストに新しいビルドを配置するときも `ararat-test-sign` で署名する。
2. `macos/scripts/vm-local-network-setup.sh` をゲストにコピーする。
   署名したあと、ゲストの GUI セッションで `bash vm-local-network-setup.sh /path/to/staged/Ararat.app` を実行する。
   スクリプトは一時プロファイルと一時ワークスペース、モックキーチェーンを使って Ararat を起動し、
   ゲストのゲートウェイを指す URL を開く。macOS が確認ダイアログを出したら「許可しない」を選ぶ。
3. 「システム設定」→「プライバシーとセキュリティ」→「ローカルネットワーク」で Ararat のスイッチがオフであることを確認する。
   設定に使った Ararat を終了し、同じ署名済みアプリと新しい一時データでチェックを実行する。

LAN へのアクセスを許可する場合は、Ararat のスイッチを入れる。macOS 26.4 で未回答の状態に戻すには、
回答前のゲストのスナップショットに戻すか、新しいゲストユーザーを使う。macOS 27.2 以降では
ローカルネットワーク設定から該当するアプリの項目を削除する。[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

チェックに失敗したとき、`window_focus_at_failure` に前面にあった別アプリのウィンドウ名と所有者を記録する。
取得できる情報は macOS が返すものに限られる。Ararat にフォーカスが戻っていれば、キーウィンドウの有無を記録する。
どの待機で失敗したかは同時に出力されるチェックのフェーズで確認できる。
HID イベントを送るチェックでは投稿前に呼んだ `CGPreflightPostEventAccess()` の結果も
`post_event_access` に記録する。
