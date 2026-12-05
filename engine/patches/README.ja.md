# エンジンのパッチセット

パッチの順序は`series`だけで定める．パスはこのディレクトリからの相対パスであり，ungoogled/genericをungoogled/macosより先に適用する．取り込んだパッチは，ungoogled-software/ungoogled-chromium（`ungoogled_tag`のタグ）と，ungoogled-software/ungoogled-chromium-macos（Chromium 156.0.8078.79向けのコミット）に由来する．両方のコミットは`../build-inputs.toml`で固定する．独自パッチは，流用したプロジェクトがあれば冒頭の行にその名前を書く．

genericのパッチはタグ158.0.8127.107-1からバイト単位で同一のまま取り込んだ．macOSの2件のうち，`add-local-network-usage-description.patch`は上流のコピーである．`disable-crashpad-handler.patch`は157の`InitialStart`のシグネチャに合わせて手作業でリベースしたもので，158.0.8127.107にも適用できる．`InitialStart`は空のsend rightを返し，`StartHandler`はfalseを返す．

両プロジェクトはBSD-3-Clauseである．LICENSEファイルは`ungoogled/generic/LICENSE`と`ungoogled/macos/LICENSE`に変更せず保存する．

## 取り込んだパッチを選んだ理由

パッチごとの維持・スキップ・対抗パッチの判断と，セキュリティ上の帰結は`docs/research/ungoogled-inventory.md` §8にある．

## 独自パッチに関する注記

`ararat/remove-screenai-sandbox-parameter.patch`は`chrome/browser/chrome_content_browser_client.cc`のsandboxパラメータからScreenAIの分岐を削除する．`disable-ai`がScreenAIを削除するため，この分岐を残すと`ScreenAIInstallState::GetInstance()`が未定義シンボルになり，リンクに失敗する．

`ararat/restore-component-updater.patch`は`components/update_client/update_checker.cc`にある`block-requests`のhunkだけを元に戻す．これによりcomponent updaterはネットワーク経由の更新確認を再び実行する．他のhunkはすべて有効のままとする．Google Safe Browsingもビルドに残す．`fix-building-without-safebrowsing`を取り込まず，`engine/args.gn`に`safe_browsing_mode=0`を設定しないためである（いずれの場合もAPIキーは設定していない）．

`ararat/viewless-bubble-anchor.patch`のもとで，chooserとファイルシステムの復元権限バブルが実行時にどこに出るかは未確認である．外部インストールのエラーダイアログは`BrowserView`を前提としているため，外部インストールをサポートするにはガードまたはパッチが必要である（我々の規則）．
