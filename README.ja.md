<p align="center">
  <img src="macos/Resources/AppIcon.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Ararat</h1>

<p align="center">
  Arcの使い心地を引き継ぐ、ChromiumベースのMac用ブラウザ
</p>

<p align="center">
  <a href="https://github.com/YosukeIida/ararat/releases/latest"><b>Mac版をダウンロード</b></a> ·
  <a href="https://github.com/YosukeIida/ararat/releases">リリースノート</a> ·
  <a href="#arcからの移行">Arcからの移行</a> ·
  <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/YosukeIida/ararat/releases/latest"><img alt="最新バージョン" src="https://img.shields.io/github/v/release/YosukeIida/ararat?label=version"></a>
  <img alt="macOS 15以降、Appleシリコン対応" src="https://img.shields.io/badge/macOS_15%2B-Apple_silicon-lightgrey">
  <a href="LICENSE"><img alt="GPL-3.0ライセンス" src="https://img.shields.io/badge/license-GPL--3.0-lightgrey"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/window-dark.webp">
    <img src="docs/images/window-light.webp" width="860" alt="Araratのメインウィンドウ。左のサイドバーにお気に入り、固定フォルダ、Todayタブが並び、右側に記事が表示されている。">
  </picture>
</p>

Araratは、タブをサイドバーにまとめて整理するMac用ブラウザです。スペースごとにタブを分け、固定したタブはそのまま残り、Todayタブは使わないまま12時間たつと自動でArchiveに移ります。

分割表示、コマンドバー、Little Window、Chrome拡張機能に対応しており、Arcのサイドバーをそのまま取り込めます。Mac間の同期はエンドツーエンドで暗号化され、アカウントは不要です（同期を使うには[自分の同期サーバー](#同期)を用意します）。

## 主な機能

### スペースとプロファイル

仕事、プライベート、読み物など用途ごとにスペースを分け、色や固定タブ、フォルダをそれぞれ設定できます。各スペースはプロファイルに属し、お気に入りとCookieがプロファイルごとに分かれるため、同じサイトでも別アカウントでログインしたまま使い分けられます。スペースの切り替えは<kbd>⌃1</kbd>〜<kbd>⌃9</kbd>で行えます。

12時間使わなかったTodayタブは自動でArchiveへ移ります。直前に移ったタブは<kbd>⇧⌘T</kbd>で戻せます。アーカイブまでの時間はSettings › Tabsで変更できます。

### 分割表示

タブをページの上にドラッグするか<kbd>⌃⇧=</kbd>を押すと、複数のページを並べて表示できます。3ペイン以上への追加にも対応しています。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/split-view-dark.webp">
    <img src="docs/images/split-view-light.webp" width="760" alt="分割表示の画面。左にルートの地図、右に章の構成が表示され、2つのタブはサイドバーの1行にまとまっている。">
  </picture>
</p>

### コマンドバー

<kbd>⌘T</kbd>でコマンドバーが開きます。そのまま文字を入力して、開いているタブの切り替え、閲覧履歴の検索、Web検索、コマンドの検索ができます。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/command-bar-dark.webp">
    <img src="docs/images/command-bar-light.webp" width="760" alt="ページの上に開いたコマンドバー。「tide」と入力すると、Web検索、開いているタブ2件、閲覧履歴のページ2件が並ぶ。">
  </picture>
</p>

### Little WindowとAir Traffic Control

Araratをデフォルトブラウザに設定しておくと、他のアプリから開いたリンクをLittle Windowで表示できます。見終わったらそのまま閉じ、残したいページは<kbd>⌘O</kbd>でスペースへ移せます。どのサイトをどのスペースで開くかは、Air Traffic Controlで指定します。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/little-window-dark.webp">
    <img src="docs/images/little-window-light.webp" width="640" alt="潮位表を表示したLittle Window。上部のバーにプロファイルメニュー、アドレス、「Open in Studio」ボタンがある。">
  </picture>
</p>

### その他の機能

- **Peek**: リンクを<kbd>⇧</kbd>クリックすると、開いているページの上に重ねて表示します。
- **動画と音声**: 別のタブで再生中の動画や音声をサイドバーに表示し、動画はピクチャ・イン・ピクチャへ切り替えられます。
- **サイドバーの非表示**: <kbd>⌘S</kbd>でサイドバーを隠せます。ポインタをウィンドウ左端に置くと一時的に表示されます。
- **ショートカットの変更**: Settings › Shortcutsで、Araratのコマンドのキー割り当てを変更できます。
- **Chrome拡張機能**: プロファイルごとに追加でき、ボタンはアドレス欄に表示されます。

## インストール

Appleシリコン搭載のMac、macOS 15以降が必要です。Developer IDで署名し、Appleの公証を受けています。

```sh
brew tap yosukeiida/ararat https://github.com/YosukeIida/ararat
brew install --cask yosukeiida/ararat/ararat
```

Homebrewを使わない場合は、[最新のリリース](https://github.com/YosukeIida/ararat/releases/latest)からZIPファイルをダウンロードして展開し、`Ararat.app`を「アプリケーション」フォルダへ移動してください。

### Preview版

新しい変更を早めに試したい場合はPreview版を使えます。通常版のAraratと同時に起動でき、データと設定は別に保存されます。

```sh
brew tap yosukeiida/ararat https://github.com/YosukeIida/ararat
brew install --cask yosukeiida/ararat/ararat-preview
```

### 確認事項とアップデート

- インストール中にHomebrewから配布元の信頼確認（`Do you want to proceed with the trust change? [y/n]`）が出ます。通常版とPreview版でそれぞれ1回表示されるので、続けるには`y`を入力してください。
- Homebrewで入れたアプリも、最初に開くときにmacOSの確認が出ます。「開く」を選んでください。
- インストール後の更新はアプリ内で行います。通常の`brew upgrade`では更新されないため、Homebrewから更新したい場合は`brew upgrade --cask yosukeiida/ararat/ararat`（Preview版は末尾を`ararat-preview`）を実行してください。

## Arcからの移行

ArcがインストールされたMacで**Settings › General › Import from Arc**を開くと、既存の環境を取り込めます。保存済みパスワードを読み取る前に、macOSからアクセス許可を求められます。

| インポートされるデータ | 移行後に改めて設定する項目 |
| --- | --- |
| スペース（色を含む）、プロファイル | Webサイトへのログイン |
| お気に入り、固定タブ、フォルダ、Todayタブ | 拡張機能 |
| Air Traffic Controlのルール | 変更したキーボードショートカット |
| 閲覧履歴、保存済みパスワード、サイトアイコン | アーカイブ済みタブ |

### Arcとの機能対応

| Arcの機能 | Araratでの対応 |
| --- | --- |
| スペースとプロファイル | 対応 |
| お気に入り、固定タブ、フォルダ | 対応 |
| Todayタブと自動アーカイブ | 対応（初期設定は12時間） |
| Split View | 対応 |
| Command Bar | 対応 |
| Little Arc | 対応（名称はLittle Window） |
| Peek | 対応 |
| Air Traffic Control | 対応 |
| ピクチャ・イン・ピクチャ | 対応 |
| スペースのテーマ | 対応（名称はLook、最大3色と粒子の質感） |
| Library | 一部対応（Archive、Downloads） |
| Boosts、Easels、Notes、ライブフォルダ、Arc Max | 非対応 |

ArcはThe Browser Companyの製品であり、Araratとは関係ありません。

## 同期

2台以上のMac間で、スペース、フォルダ、タブ、Archiveを共有できます。データは各Mac上で暗号化されるため、同期サーバー側で内容を読み取ることはできません。アカウントは不要で、リンクと8桁のコードを使ってMac同士をペアリングします。なお、閲覧履歴、Cookie、パスワードは同期されません。

標準の同期サーバーは一般には開放していないため、同期を使うには自分の同期サーバーを用意する必要があります。構築手順は[同期サーバーのREADME](server/README.ja.md)を参照してください。

## セキュリティとプライバシー

> [!WARNING]
> **危険なサイトやダウンロードを警告しません**
>
> Araratは、Chromeがこの警告に使っているGoogle Safe Browsingを無効にしています。フィッシングサイトやマルウェアを配布するサイトを開いても警告は表示されず、ダウンロードしたファイルも既知の脅威リストとは照合されません。ダウンロードの情報がSafe Browsingへ送信されることもありません。
>
> ダウンロードしたアプリを最初に開く際のmacOSによる検査は、引き続き機能します。

検索候補は初期設定で有効になっており、コマンドバーに入力した文字が検索エンジンへ送信されます。無効にしたい場合はSettings › Generalで変更できます。

サードパーティCookieは初期設定でブロックされます。あわせて、データの販売や共有をしないようWebサイトに求める信号も送信します。

## 制限事項

広告ブロック機能は内蔵していません。必要な場合は拡張機能を追加してください。

Spotifyは現時点で再生できません。保護された動画や音楽の一部は再生できますが、配信サービスによっては必要になるVMP署名がAraratにはなく、他のサービスでも再生できない場合があります。

## 開発

AraratはSwiftとRustで書かれており、パッチを当てたChromium上で動作します。ビルドとテストの手順は[Araratの開発](docs/development.ja.md)、設計は[アーキテクチャ](docs/architecture.ja.md)にまとめています。

## 名前の由来

Ararat（アララト山）は、ノアの箱舟（Ark）が流れ着いた山です。「Ark」と「Arc」が同じ発音であることにちなんでいます。

## ライセンス

Araratは[GPL-3.0](LICENSE)ライセンスのもとで公開されています。

---

この文書は`README.md`の日本語訳です。内容に相違がある場合は英語版を優先します。
