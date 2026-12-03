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
   設定済みのゲストディスクを保存し、以後のテストでも同じヘルパーと署名IDを使う。

## チェックの実行

`guest-u16matrix.sh` が開発用バンドル（`net.iodine2.ararat`）を配置し、`ararat-test-sign` で署名する。
`guest-u16matrix.sh` と `guest-exitchecks.sh` は、チェックの開始前に、ステージにある `vm-local-network-setup.sh` をゲストのGUIセッションで毎回実行する。
ヘルパーは一時プロファイルと一時ワークスペース、モックキーチェーンを使ってAraratを起動し、ゲストのゲートウェイを指すURLを開く。
確認を終えると、セットアップ用プロセスを終了する。

ゲートは配置したバンドルの主実行ファイルからMach-O UUIDを取得する。有効な記録があるUUIDはそのまま通過する。
未記録のUUIDは、ヘルパーがAraratの英語版ローカルネットワーク確認ダイアログで **Don't Allow** を押してダイアログが閉じるか、
`nehelper` が `net.iodine2.ararat` のそのUUIDを受け取り、同じスレッドで保存済みの拒否を適用したことを今回のライブログで確認できれば通過する。
未記録のUUIDについて今回の証拠を確認できない場合や、記録を読み取れない場合、形式が不正な場合、コンソールユーザー以外が記録を所有している場合は、エラーを表示して終了する。
記録ディレクトリもコンソールユーザーが所有し、グループとその他のユーザーに書き込み権限がないことを確認する。

macOS 26.4の `ararat-test` では、保存済みの拒否のログで一度通過したビルドを再実行すると、
UUIDキャッシュにヒットして拒否のログが出なかった。ゲスト再起動後の初回実行でも、新しい証拠は得られなかった。
ゲートは拒否を確認したUUIDごとに、ゲストユーザーの `~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate/` に記録を保存する。
この場所なら `/Library/Preferences/` 以下にある `nehelper` のシステムUUIDキャッシュと同じゲストディスクに保存でき、コンソールユーザーの権限で書き込める。
クリーンイメージからゲストを作り直すと、両方が失われる。

記録の1行目にはUUID、2行目には拒否の証拠が入る。ログから手動で復旧した記録では、3行目に `Source: /absolute/guest/path` の形式で保存済みログのゲスト内の絶対パスを書く。
パスの後ろには、空白を1つ挟んで括弧書きの注記を加えられる。復旧した記録を使う間は、指定したパスに読み取り可能なログファイルを置く。

ゲストのGUIセッションで個別に確認するには、`bash ~/stage/scripts/vm-local-network-setup.sh ~/ararat-app/Ararat.app` を実行する。

ゲストでAraratのローカルネットワーク設定を変更した場合は、`rm -rf ~/Library/Preferences/net.iodine2.ararat.vm-local-network-gate` でゲートの記録を消去する。次回のチェックでは新しい証拠が必要になる。
LANへのアクセスを許可する場合は、Araratのスイッチを入れる。macOS 26.4で未回答の状態に戻すには、
回答前のゲストのスナップショットに戻すか、新しいゲストユーザーを使う。macOS 27.2以降では、
ローカルネットワーク設定から該当するアプリの項目を削除する。
[Apple TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy#Reset-local-network-state)

キーウィンドウ待ちがタイムアウトしたときは、macOSから取得できた別アプリのウィンドウ名と所有者を
`window_focus_at_failure` に記録する。Araratが前面にいればキーウィンドウの有無を記録する。
`post_event_access` は、macOSがHIDイベントの送信を許可しているかを示す。
HIDイベントを送信する直前に記録する。キーウィンドウ待ちが送信前にタイムアウトした場合も記録する。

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
