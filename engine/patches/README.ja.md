# エンジンのパッチセット

パッチの順序は`series`だけで定める．パスはこのディレクトリからの相対パスであり，ungoogled/genericをungoogled/macosより先に適用する．取り込んだパッチは，ungoogled-software/ungoogled-chromium（`ungoogled_tag`のタグ）と，ungoogled-software/ungoogled-chromium-macos（Chromium 159.0.8154.112向けのコミット）に由来する．両方のコミットは`../build-inputs.toml`で固定する．独自パッチは，流用したプロジェクトがあれば冒頭の行にその名前を書く．

genericのパッチはタグ159.0.8154.112-1からバイト単位で同一のまま取り込んだ．macOSの2件のうち，`add-local-network-usage-description.patch`は上流のコピーである．`disable-crashpad-handler.patch`は157の`InitialStart`のシグネチャに合わせて手作業でリベースした．固定した上流のコミットも同じ変更になり，差は空白だけである．`InitialStart`は空のsend rightを返し，`StartHandler`はfalseを返す．

両プロジェクトはBSD-3-Clauseである．LICENSEファイルは`ungoogled/generic/LICENSE`と`ungoogled/macos/LICENSE`に変更せず保存する．

## 取り込んだパッチを選んだ理由

パッチごとの維持・スキップ・対抗パッチの判断と，セキュリティ上の帰結は`docs/research/ungoogled-inventory.md` §8にある．

## 独自パッチに関する注記

`ararat/remove-screenai-sandbox-parameter.patch`は`chrome/browser/chrome_content_browser_client.cc`のsandboxパラメータからScreenAIの分岐を削除する．`disable-ai`がScreenAIを削除するため，この分岐を残すと`ScreenAIInstallState::GetInstance()`が未定義シンボルになり，リンクに失敗する．

`ararat/restore-component-updater.patch`は`components/update_client/update_checker.cc`にある`block-requests`のhunkだけを元に戻す．これによりcomponent updaterはネットワーク経由の更新確認を再び実行する．他のhunkはすべて有効のままとする．Google Safe Browsingもビルドに残す．`fix-building-without-safebrowsing`を取り込まず，`engine/args.gn`に`safe_browsing_mode=0`を設定しないためである（いずれの場合もAPIキーは設定していない）．

`ararat/daily-component-updater.patch` は，コンポーネントの自動確認が成功した時刻を Local State に保存し，その時刻から24時間は新たな自動確認を始めない．起動時は既定で2分待つ．Chromium のスイッチで初期待機を変更でき，以後のタイマーはスリープを除く稼働時間の5時間ごとに発火する．成功時刻が未記録か未来にある場合は，次回の発火時に確認する．バッチ全体が失敗した場合は前回の成功時刻を保持する．バッチ全体が成功した場合は，個別のコンポーネントが失敗しても完了時刻を記録し，24時間の経過後に最初のタイマー発火時に再確認する．新規プロファイルで Widevine の初回ダウンロードが失敗すると，保護されたメディアを再生できるまで1日とタイマーの待ち時間がかかることがある．`chrome://components` の「Check for update」からすぐに再試行を要求できる．テストでは偽時計で，個別のコンポーネントが失敗した場合の1日1回の制限，実行中のバッチとの重複防止，再起動，24時間の経過，時計の巻き戻しを確かめる．

`ararat/safe-browsing-proto-path.patch`は，Chromium 159で移動したGNのパスを直す．`missing-dependencies.patch`が古いパスを参照しているためである．固定するungoogled-chromiumのタグが新しいパスを参照したら削除する．

`ararat/disable-ambient-sign-in.patch`は，Chromium 159がorigin trialのために有効にしたWebAuthnのambient sign-inを無効にする．アカウントの一覧はChromiumのツールバーに付くバブルで表示される．Araratのウィンドウでは要求が通常の権限ダイアログに届き，Allowを押すと，アカウント名を示さずに先頭のアカウントでサインインする．無効にすると，Chromiumは158と同じく，この要求を自動入力の要求として扱う．

`ararat/passwords-async-authentication.patch`は，端末の認証をすべて，ChromiumがTouch IDの時に既に使う`LAContext`の画面に1本化する．Touch IDの無いMacでは，ChromiumがUIスレッドで`AuthorizationCopyRights`を呼んでいたため，利用者が答えるまでAraratは応答も終了もできなかった．どちらの場合も，`Cancel`を呼ぶと画面が閉じる．

`ararat/disable-code-sign-clone.patch`は，Chromiumが一時フォルダ`code_sign_clone`に主実行ファイルのハードリンクを作る機能を無効にする．リンクができると，macOSはそれを実行中のアプリのパスとして返すことがある．パスは起動のたびに変わるので，利用者が答え済みのローカルネットワークの許可を，macOSがもう一度確認することがある．このリンクは，実行中にbundleが置き換えられるブラウザのためのものである．SparkleはAraratの終了後に置き換える．

`ararat/stop-keyless-safe-browsing-updates.patch` は，キーが未設定を表す `dummytoken` か空文字列の場合に Safe Browsing V4 のローカルリスト更新タイマーを開始しない．Ararat の出荷構成はキーを設定していないため，`dummytoken` が使われる．テストでは偽時計で両方の値を検査し，起動直後，アイドル中，再起動後の URL ローダーへの要求を数える．

`disable-ai`がPDFビューアのSearchify通知を削除するため，その通知を検証するブラウザテストは除外する．

Web Store用のパッチはフレーム保護を復元し，対象のストア拡張機能とポリシーによる修復対象の拡張機能に厳格なコンテンツ検証を適用する．プライベートとゲストのプロファイルでは権限ダイアログの前にインストールを拒否する．操作元のタブを閉じるとダイアログも閉じてインストールを中止する．fixtureとサインアウト状態の実ストア検査では，ポリシーとインストール完了のダイアログを識別し，OmahaのPOSTを観測する．拡張機能の手動更新の結果はSettingsに表示する（`docs/architecture.ja.md`の§9）．

ブランド表示用のパッチは，Web Storeのインストール完了見出しとサインイン案内，macOSの権限説明とファイルの種類，PDFビューア名に製品名を反映し，バージョンページの画像を差し替える．`CHROMIUM_SRC`にパッチ適用前のChromiumソースのパスを指定すると，各コマンドは対応するGRIT翻訳パッチを標準出力に書き出す．

```sh
uv run --script engine/scripts/webstore-branding-strings.py "$CHROMIUM_SRC"
uv run --script engine/scripts/product-branding-strings.py "$CHROMIUM_SRC"
```

`ararat/link-peek.patch`は実入力のリンク操作を識別し，renderer preferencesに従って元ページが遷移する前にブラウザへ問い合わせる．対象となる`_blank`リンクにはChromiumが生成したWebContentsを使う．ネイティブのリンクメニューにPeekを開くコマンドを追加し，ページからの終了要求をホストに転送する．

`ararat/viewless-bubble-anchor.patch`のもとで，chooserとファイルシステムの復元権限バブルが実行時にどこに出るかは未確認である．外部インストールのエラーダイアログは`BrowserView`を前提としているため，外部インストールをサポートするにはガードまたはパッチが必要である（我々の規則）．
