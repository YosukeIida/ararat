# TASK-171　危険なサイトとダウンロードに警告する情報源の比較

2026-12-27 時点の比較である．情報源はまだ決めていない．公式の文書と規約，Chromium 159.0.8154.112 と Ararat のエンジン（158.0.8127.107）のソース，Compass の commit を読んだ結果で，キーの取得，実際の API の応答，警告の表示は試していない．規約の読みは法律の専門家の判断ではない．

## 結論

**Google Safe Browsing の v5 を，Ararat 専用の API キーで，端末に一覧を置く方式（Local List Mode）で使うことを勧める．** ダウンロードは，URL の照合と macOS の Gatekeeper・XProtect で守り，ファイルの情報は Google に送らない．

- 比べた中で，フィッシング，マルウェア，ダウンロードの URL を 1 つでまとめて扱え，無償で，配布するブラウザに使えると読めるのはこれだけである．
- 照合と警告の処理は Chromium に入っている．足すのは，キーを渡す小さい patch，v5 の有効化，設定の画面である．
- Google に渡るのは，一覧の更新時の IP アドレスと，一覧に一致した時の URL のハッシュの先頭 4 バイトである．URL は渡らない．
- v4 では始めない．Google は v4 のサポートを 2027-03-31 に終える（[Google の通知を引用した Brave の issue](https://github.com/brave/brave-browser/issues/56023)．v4 の公式の文書も [deprecated](https://developers.google.com/safe-browsing/v4) と書く）．Chromium 158 と 159 の既定は v4 なので，v5 を明示して有効にする．

これは，API キーを設定しないという 2026-12-05 の決定を変える提案である．

## 比較

「使えるか」は，無償で配る GPL-3.0 のブラウザの既定として使えるかを指す．

| 候補 | 守れる範囲 | 使えるか | 費用 | 外に送る情報 | 更新と遅れ | 組み込みと保守 |
| --- | --- | --- | --- | --- | --- | --- |
| **Safe Browsing v5，端末の一覧（勧め）** | フィッシング，マルウェア，不要なソフト．Chromium はダウンロードの URL と拡張機能の一覧も使う | 非商用なら読める．キーの配り方に条件がある | 無償．割り当ての上限あり | 更新時の IP．一致時だけハッシュの先頭 4 バイト | サーバーが間隔を指定する．Brave と Compass の文書では約 30 分 | 小．Chromium の実装を使う |
| Safe Browsing v5，即時の確認と OHTTP | 上と同じで，新しいサイトに強い | 同上．中継の事業者との契約が別に要る | API は無償．中継は別 | 安全な一覧に無いサイトごとにハッシュの先頭．IP は中継だけが見る | ほぼ即時 | 中〜大．Google のビルドに限る処理を外し，中継を用意する |
| Safe Browsing の URL の照会（`urls.search`） | フィッシング，マルウェア，不要なソフト | 非商用なら読める | 無償 | **見た URL そのもの**．Google は第三者にも渡せる | 即時 | 中．新しく作る |
| Google Web Risk | フィッシング，マルウェア，不要なソフト | 商用でも使える | 端末の一覧との一致の確認が 1,000 件 50 ドル | Safe Browsing と同様．Lookup は URL | 一覧の更新はサーバーが指定 | 中．Chromium の通信の形と違う |
| URLhaus | マルウェアを配る URL だけ．フィッシングは対象外 | 個人の非営利の利用は読める．ブラウザでの配布は未確定 | 無償．量に上限 | 一覧を配るだけなら IP | 5 分ごとに生成 | 中〜大．照合と配布を作る |
| PhishTank | フィッシングだけ | データは商用でも使えると読める．再配布は未確定 | 無償 | 同上 | 1 時間ごと | 中〜大 |
| OpenPhish | フィッシングだけ | **使えない**と読める | 無償版は個人の利用だけ | 同上 | 無償版は 12 時間ごと | — |
| Phishing.Database | フィッシングだけ | MIT License．元のデータの権利は未確定 | 無償 | 同上 | 「regularly」とだけ書く | 中〜大 |
| Gatekeeper，XProtect | 開いたアプリのマルウェア．サイトは守らない | 使える．OS の機能 | 無償 | Apple が開く時に確認する | XProtect は既定で毎日，公証の取り消しはより頻繁 | 不要．今も働く |
| WebKit の警告 | フィッシング，マルウェア | WKWebView の中だけ | 無償 | ハッシュを Apple と Google に | Apple が管理 | Chromium のページには使えない |
| 遮断する DNS（1.1.1.2，Quad9） | フィッシングとマルウェアの**ドメイン** | 使えると読める．ブラウザの既定にする可否は明記なし | 無償 | **見たすべてのドメイン**と IP | 事業者が管理．Quad9 は 1 日数回〜ほぼ即時 | 小〜中．警告の画面は別に作る |
| 使わない | macOS の機能だけ | — | 無償 | 今と同じ | — | 設計書の条件を直す |

## 規約の読み

### Google Safe Browsing

**読めること**

- 非商用なら使える．「The Safe Browsing API is for non-commercial use only (meaning “not for sale or revenue generating purposes”)」（[Usage Restrictions](https://developers.google.com/safe-browsing/v4/usage-limits)）．無償で配り，収入が無い今の Ararat は当てはまる．
- 自分のキーを入れたソフトは配れる．Chromium の文書は「Software distribution with keys acquired for yourself is allowed, but the keys themselves cannot be shared with parties outside the legal entity that accepted the API ToS」と書く（[api_keys.md](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/api_keys.md)）．Google の担当者は 2021 年に，Safe Browsing は「available to third parties for non-commercial use」と答えた（[chromium-packagers](https://groups.google.com/a/chromium.org/g/chromium-packagers/c/SG6jnsP4pWM)）．
- キーを公開の repo に置けない．「Developer credentials may not be embedded in open source projects」（[Google APIs Terms](https://developers.google.com/terms) 4.b.1）．
- 警告を出せるのは，30 分以内に更新を受けた時だけである（[Terms](https://developers.google.com/safe-browsing/terms) 4）．古い一覧だけで警告しない．
- 利用を始める前と警告のたびに，Google の名前と，完全ではないことを示す（同 2）．

**未確定のこと**

- GPL-3.0 のアプリの**バイナリ**にキーを入れることが，「embedded in open source projects」に当たるか．上の担当者は「I would assume that embedding them in the binary similar to what Chrome does is sufficient」と書いたが，推測の形で，規約の文ではない．同じ api_keys.md には「Your keys are not for distribution」という文もある．GNOME は同じ条項を理由に [Epiphany から外す必要があると見た](https://gitlab.gnome.org/GNOME/epiphany/-/work_items/682)．
- バイナリからキーを取り出せるので，「keep your credentials confidential」をどこまで求められるか．キーをこの API だけに制限すれば，被害は割り当ての消費に限られる．
- 寄付，有料の同期，検索エンジンからの収入を始めた時に，「revenue generating」に当たるか．始める前に見直す．
- 割り当ての既定の件数．公式の文書は，管理画面で見るようにと書くだけで，件数を示さない．増やす申請はできるが，審査がある．
- 公式の [v5 の一覧の表](https://developers.google.com/safe-browsing/reference/Local.Database) に，Chromium が要求するダウンロードの URL（`mwb-4b`）と拡張機能（`mcrx-16b`）が無い．第三者のキーで受け取れるかは，実際のキーで見るまで分からない．

### Google Web Risk

[料金表](https://cloud.google.com/web-risk/pricing) では，一覧の取得は無償，一致の確認（`hashes.search`）は 1,000 件 50 ドルで，無料枠の記載は無い．Lookup は月 10 万件まで無償だが，見た URL をすべて送る．[概要](https://docs.cloud.google.com/web-risk/docs/overview) には「The information returned by the Web Risk must not be redistributed」とある．利用者が増えるほど owner の支払いが増えるので，収入が無い間は合わない．Safe Browsing の非商用の条件から外れた時の移行先になる．

### 公開の一覧

- **URLhaus**（[規約](https://abuse.ch/terms-of-use/)，2026-10-21 更新，[API](https://urlhaus.abuse.ch/api/)）: 認証した利用者が「for not-for-profit purposes」で使えることは読める．一覧の取得には個人の Auth-Key が要る．多数の利用者に配ることは書かれておらず，「copy, adapt, alter」には同意を求めるので，未確定である．フィッシングは「Phishing is not Malware」として受け付けない．
- **PhishTank**（[規約](https://phishtank.org/terms.php)）: 「the “Data” … are available for commercial use without charge」と読める．一方でサービスは「only for your own personal use」とし，ページの冒頭は別の Cisco の規約を参照させる．再配布は未確定である．
- **OpenPhish**（[規約](https://openphish.com/terms.html)）: 「solely for your personal use」で，書面の許可なく第三者に渡すことを禁じる．ブラウザには使えない．
- **Phishing.Database**（[README](https://github.com/Phishing-Database/Phishing.Database)）: MIT License だが，「we can't guarantee that none of them are subject to third-party terms」と断っている．
- まとめた一覧（malware-filter など）は OpenPhish や URLhaus を元にするので，元の条件が消えるとは言えない．

一覧を組み合わせると，配布の許可，誤検出への対応，更新の配信をすべて Ararat が受け持つ．守れる範囲を Google の一覧と比べた数字は，この調査では見つけていない．

### DNS

Cloudflare の [1.1.1.1 for Families](https://developers.cloudflare.com/1.1.1.1/setup/) は，危険なドメインに `0.0.0.0` を返す．[規約](https://developers.cloudflare.com/1.1.1.1/terms-of-use/) は，組み込む ISP と機器の会社に名前の表示を求めるが，ブラウザには触れない．[Quad9](https://quad9.net/support/faq/) は誰でも無償で使え，大きな通信量は事前の連絡を求める．どちらもドメイン単位なので，正当なサイトの中の危険なページや，ファイルは区別できない．止めた時は接続の失敗に見える．見たドメインがすべて 1 社に渡り，社内の DNS や VPN とも衝突するので，既定には向かない．

## macOS の仕組みで足りるか

足りない．サイトの警告には使えず，ダウンロードの一部だけを守る．

- **Gatekeeper と XProtect**: XProtect はアプリの初回の起動，変更，定義の更新の時に調べる（[Apple の説明](https://support.apple.com/guide/security/protecting-against-malware-sec469d47bd8/web)）．Chromium は，macOS が隔離の印を付けたファイルに入手元を書き足す（`components/services/quarantine/quarantine_mac.mm`）．Ararat のコードに，これを止める変更は見つからなかった．ダウンロードした時点では警告しない．パスワードを盗むページや，利用者に命令を貼らせるページは防げない．
- **WebKit の警告**: 公開の [`isFraudulentWebsiteWarningEnabled`](https://developer.apple.com/documentation/webkit/wkpreferences/isfraudulentwebsitewarningenabled) は，WKWebView が開くページにだけ効く．URL を渡して判定だけを受け取る公開の API は見つからなかった．WebKit の中では，非公開の `SafariSafeBrowsing` の `SSBLookupContext` を呼ぶ（[SafeBrowsingUtilities.mm](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/Cocoa/SafeBrowsingUtilities.mm)）．OS の更新で止まりうるので使わない．裏の WKWebView で同じページを開く方法は，通信が 2 回になるので採らない．

## ほかのブラウザ

| ブラウザ | 方法 |
| --- | --- |
| Brave | Google Safe Browsing．[自社の中継](https://support.brave.app/hc/en-us/articles/15222663599629-Safe-Browsing-in-Brave) で IP を隠す．ダウンロードはファイル名と URL を除き，ハッシュを中心に送る．v5 への移行の issue が開いている |
| Vivaldi | Google Safe Browsing の [v5 の標準の方式](https://help.vivaldi.com/desktop/privacy/privacy-settings/)．Google に直接つなぐ．即時の確認は，見たページごとにハッシュを送るので使わない |
| Helium | なし（`safe_browsing_mode=0`）．[追加の要望](https://github.com/imputnet/helium/issues/1487) は開いたまま．同梱の uBlock Origin の一覧が一部を補う |
| ungoogled-chromium | なし（`safe_browsing_mode=0`）．Google と通信するためで，[FAQ](https://ungoogled-software.github.io/ungoogled-chromium-wiki/faq) は uBlock Origin を勧める |
| Compass | Google Safe Browsing．12 月 26 日に専用のキーを足した（下） |

Compass の 2 つの commit は `3686b736` と `5990ce62` で，手元の写しの HEAD（`647cb87e`）には入っていない．

- キーは Safe Browsing の一覧と照合にだけ渡す．`google_api_key` に入れると，ほかの Google のサービスも動くためである．
- キーは repo に置かず，ビルドする機械から取る．キーが無いとリリースの作成を止める．
- 強化保護（Enhanced）は無くした．試した結果，標準と同じ物しか止めず，Google に送る量だけが増えたと書いている．
- ダウンロードの照会は止めた．Google が Chrome 以外のキーを 400 で断ると書いている．
- v5 を有効にする変更は，読んだ `browser/feature_overrides.cc` には無かった．v4 のままに見える．

## 勧めの方式の中身

### Chromium 159 での組み込み

| 必要な変更 | 場所 |
| --- | --- |
| キーをこの API にだけ渡す | v5 の更新 `v5_update_protocol_manager.cc:193` と照合 `v5_search_hashes_util.cc:237`．どちらも `GetAPIKey()` を呼ぶ |
| v5 を有効にする | `kLocalListsUseSBv5`（`features.cc:453`，既定は無効） |
| キーが無いビルドで通信しない | 今の `stop-keyless-safe-browsing-updates.patch` は v4 だけを止める．v5 の `ScheduleNextUpdateInternal` に同じ条件が要る |
| ダウンロードの照会を止める | `check_client_download_request_base.cc` の `pingback_enabled_` |
| キーを公開しない | `engine/args.gn` は repo にあり，ハッシュも固定される．キーは別に渡し，ソースの公開物に入らないことを試験で確かめる |
| 設定と表示 | Privacy に入り切りと，Google の名前，完全ではないことの説明を置く．警告の文は「Chrome has built-in safety features」と書くので，製品名の置き換えを見る |

規模は，Compass のキーの commit が試験と文書を含めて 14 ファイル，329 行の追加で，Ararat の patch も同じ程度と見積もる．設定の画面は別に要る．保守は，Chromium の更新ごとに上の数か所と，試験用のページでの警告を見ることである．v4 の削除が進むと，patch の一部は不要になる．

### 送る情報と中継

- 起動から 1〜5 分後に最初の更新を行い，以後はサーバーが指定した間隔で行う．Google は IP アドレスを見る．Google は「only uses the IP addresses for essential networking needs and for anti-DoS purposes」と書く（[Overview](https://developers.google.com/safe-browsing/reference)）．
- 中継は技術的には置ける．Brave は行っている．Ararat の Cloudflare Worker に置くと，IP を Google から隠せ，キーをアプリに入れずに済む．一方で，owner のサーバーが利用者の IP とハッシュの先頭を扱うことになり，止まると全員の警告が止まる．Worker の無料枠は [1 日 10 万件](https://developers.cloudflare.com/workers/platform/limits/) で，30 分ごとの更新なら 1 日中使う利用者で約 2,000 人分である．第三者向けに同じ働きの API を作ることを禁じる条項（Google APIs Terms 4.a.1）に，自分のアプリだけの中継が当たるかは未確定である．
- 最初は直接つなぐことを勧める．通信先は 1 か所の定数なので，後から中継に変えられる．
- OHTTP は見送る．Google の文書は，中継の側に OAuth の認証を求める．Chromium の既定の中継は Chrome 用で，即時の確認は Google のビルドだけで動く（`hash_realtime_utils.cc:149`）．

### 残る穴

- 一覧の更新から次の更新までに現れたサイトは防げない．Google は v4 について，見逃したフィッシングの 25〜30% が一覧の古さによると書く（[移行の案内](https://developers.google.com/safe-browsing/reference/Migration.From.V4)）．v5 でも端末の一覧だけを使う方式には，同じ種類の遅れが残る．
- ダウンロードの警告は，既知の危険な URL と，危険な種類のファイルに限る．ファイルの中身の評判は見ない．

## 調査で見つけた今の問題

ソースを読む限り，今の Ararat は，実行ファイルなど対象の種類をダウンロードすると，Google（`sb-ssl.google.com`）に照会を送る．照会には，ファイルの URL，参照元，ハッシュが入り，キーは `dummytoken` になる．Safe Browsing の設定が既定で有効で，照会を止める条件にキーの有無が無いためである．Compass の記録どおりなら Google は断るので，利用者は情報を送るだけで守られない．実際の通信は確かめていない．どの情報源を選ぶ場合も，また使わない場合も，止める必要がある．

## 勧めが間違いになる条件

1. 専用のキーで v5 の一覧を取れない．または，フィッシングとマルウェアの一覧の更新を続けられない．
2. Google が，GPL のアプリのバイナリにキーを入れることを認めないと答える．この場合は，中継にキーを置く案を先に検討する．
3. Ararat が収入を得る．Web Risk の費用か，別の情報源を選び直す．
4. 割り当てが利用者の数に足りず，増やす申請が通らない．
5. owner が，IP アドレスを Google に渡すことを受け入れない．この場合は，中継を最初から置くか，使わないことにする．

1 は，キーを取った後の小さい試作で最初に見る．ダウンロードの URL の一覧だけが取れない時は，サイトの警告を先に出し，ダウンロードは macOS に任せる．

## owner が決めること

1. 2026-12-05 の決定を変え，Google Safe Browsing を使うか．使わないなら，docs/architecture.md の §4.9 の「日常利用の条件」を直す．
2. 使うなら，Google に直接つなぐか，Ararat の Worker で中継するか（勧めは直接）．
3. 既定で有効にするか（勧めは有効．設定で切れるようにする）．規約は利用の前の説明を求めるので，最初の起動の画面に 1 文を置く．
4. バイナリに入れたキーの扱いが未確定のまま進めるか，先に Google の窓口に聞くか．
5. owner の Google Cloud の project でキーを作ること．登録と規約への同意は owner だけができる．この調査では行っていない．
6. ダウンロードの照会を，情報源の決定を待たずに止めるか（勧めは，先に止める）．
