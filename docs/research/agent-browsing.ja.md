# agentによるブラウザ操作: 外部のcoding agentがownerのブラウザで作業する

状態: 調査メモ，2026-12-05．英語版（正本）は`agent-browsing.md`．ここでは何も決めていない．ownerの判断が必要な点は§10にある．

## 1. 問い

Arcは2026-12-22に動かなくなる（2026-10-22に発表．開発は2025年に止まっていた）．Claude in Chrome（Claudeがログイン済みのブラウザで作業するためのAnthropicの拡張機能）は，Google Chromeだけに対応し，他のChromium系ブラウザには対応しない．したがって，端末からagentを使うArcの利用者には，agentに自分のブラウザで作業させ，その続きを自分が引き取る公式の手段が無い．

ownerは，外部のcoding agent（Claude Code，Codex）がownerのログインを使って作業し，その間もownerがブラウズを続けられること，そしてagentのページをownerがAraratの操作の流れ（サイドバー，space）の中で引き取り，また返せることを求めている．

目的は，Arcの操作の流れの中でのこの受け渡しであり，新規性ではない．§4のとおり，agentが操作できるArcの後継はすでにいくつもある．

## 2. ownerが定めた条件（2026-11-11の設計の議論）

- agentはブラウザの外（Claude Code，Codex）で動く．ブラウザにはAIを入れない
- agentはownerの既存のログインを使う．agent用のprofileを別に作る案は，すべてのログインが倍になるので退けた
- Google Chromeは使わない
- agentが借りるものは範囲を区切る．どのprofileか，どのオリジンか，送信してよいか

## 3. 現在の方式

| 種類 | 例 | agent | ログイン | つなぎ方 |
|---|---|---|---|---|
| agent専用のブラウザ | agent-browserが起動するブラウザ，ClaudeとCodexのアプリ内のブラウザ，Browserbase | 外，またはアプリの中 | 別 | CDP，またはアプリの内部 |
| userのChromeに外からつなぐ | browser-harness，Chrome DevTools MCPの`--autoConnect`，agent-browserの`--cdp` | 外 | userのもの | CDP（Chrome DevTools Protocol．デバッグ用のプロトコル） |
| 拡張機能 | Claude in Chrome（Google Chromeだけ） | 外 | userのもの | 拡張機能のAPI |
| AIブラウザ | Comet，Dia | 内蔵（提供元のAI） | userのもの | 内蔵 |
| agentとの共用のために作ったブラウザ | ego lite（§5） | 外 | userのもの（profileの単位） | ネイティブの接続部を介した`ego-browser`のCLI |

外からつなぐ種類では，ブラウザはagentの存在を知らない．agentのタブという概念も受け渡しも無く，agentのタブはuserのタブに混ざる．

## 4. agentが操作できるArcの後継

byearc.comは106のArcの後継を挙げており（2026-12-05に確認），いくつかはMCPサーバやagentの機能を掲げている．このメモのために読んだものを下に示す．注記の無い行は作り手自身の記載で，実物では確かめていない．

| ブラウザ | エンジン，ライセンス | つなぎ方 | agentが作業する場所 | 受け渡し | 範囲の区切り |
|---|---|---|---|---|---|
| Arx | Helium由来のChromiumとネイティブのSwiftのUI．GPL-3.0（`CaptureContext/arx-browser`）．public beta 1.0.0，macOS 27 | ローカルのMCPサーバ．`arx`コマンドがクライアントの設定を書く．接続はArxでの承認を待つ | 「見てよいspace」 | 「サイトがパスワードを求めると，assistantはページをあなたに渡す」 | 能力ごとの付与．「Always ask」「Ask before removing」「Never ask」．15分の許可 |
| BrowserOS（neo） | Chromiumのfork（ungoogled-chromiumを謝辞に記載）．AGPL-3.0 | `127.0.0.1`のMCP．手元のagentに自動で接続する | 「Signed in as you」．「agentごとに専用のタブグループ」（キャプションには，グループを開いて選択するとある） | 「ログインで止まると通知し，userが手伝い，agentが続ける」 | 記載なし |
| Flecha | Chromium 158のfork．MIT．0.1.6（2026-11-23）．Arc風のサイドバーとSpaces | tokenで守った`127.0.0.1`のMCP．有効にするまで止まっている | userのタブ．「agentが何をしているかをサイドバーに表示する」 | 記載なし | 接続のオンとオフだけ |
| Yab | Apache-2.0（architecture §1） | MCPなど，外部のagentのクライアント向けの口 | agent用のタブ | 記録なし | 影響のある操作の確認．agentのタブは同期しない（`yab-feature-gap.md`，`yab-sync.md`） |
| Tangent | de-GoogleしたChromium，RustのGPUIのUI．alphaの順番待ち | 内蔵のMCPサーバ，CDPのすべて | 記載なし | 記載なし | 「agentごと，サイトごと，取り消し可能」（宣伝文） |
| Journey | エンジンの記載なし．beta | Claude Code・Cursor・Codex向けのMCP．有効にしたときだけ`localhost:9222`のCDP | 記載なし．プライベートウィンドウにはagentが入れない | 記載なし | agentは公開のボタンを押さない |

読めていないもの: Meridian（掲載先が503を返した），Yabの現在のマニュアル（Yabの行はAraratの過去のYabの調査による），Arx・Flecha・BrowserOSのrepoのコード．

したがって，agentが操作できるArc風のブラウザは新しくない．差が出うる点は§8に挙げたが，どれも確かめていない．

## 5. ego lite

公開の文書，更新履歴，比較ページ，規約，プライバシーポリシーと，MITのrepo `citrolabs/ego-lite`（`1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`の時点）を読んだ．

- **製品:** CITRO LABS PTE. LIMITED（シンガポール）のChromiumのブラウザで，macOSとWindowsに対応する．0.6.4.31（2026-12-04）．提供元は「あなたとAI agentが並行して作業するブラウザ」と説明する
- **規約（2026-12-05に確認）:** Citroは製品の権利をすべて留保し，用途を個人・非商用に限り，法が認める場合を除いてリバースエンジニアリングを禁じる．したがってAraratは公開の文書とMITのrepoだけを使い，アプリの解析は静的なものも含めて行わない
- **公開されている部分:** MITのrepoにあるのは，agent側のJavaScriptのランタイムとskillである．ブラウザ本体と，ランタイムを載せる`ego-browser`のCLIは，非公開のアプリに含まれる
- **agentからの操作:** agentは`ego-browser`のskillを読み，snapshot・click・fill・gotoを呼ぶJavaScriptを1つ渡して，1回で実行させる．生のCDPも`page.cdp()`・`task.cdp()`で使える
- **Space:** 「ego(lite)の中のページのまとまり」で，「タスクと主導権の状態をまとめる」もの．ウィンドウでも，profileでも，headlessのブラウザでもない．userは切り替えて見たり引き取ったりでき，agentはログイン・CAPTCHA・2段階認証で`handOff()`を呼ぶ．userが開いたタブはagentから守られる
- **Spaceは認可の境界ではない:** Spaceは，profileのcookieをuserのタブや他のSpaceと共有する．文書は，Spaceの名前が違うことを「ログイン・Profile・サイトの権限が分かれている証拠とみなさない」と書く．skillの文書は，agentのSpaceからprofile全体のcookieを消すと，3,478個のcookie（1,161ドメイン）すべてに及ぶと書く．ログインが分かれるのはprofileの単位だけである
- **制限:** オリジンの制限と送信前の確認は製品の機能として無い．CDPでのcookieの読み出しは0.6.4.22から既定で拒否される（about:flagsで解除できる）．プライバシーポリシーは，agentは保存したパスワード・認証cookie・session tokenを読めないと書く．`Network.clearBrowserCookies`のようなprofile全体に及ぶ命令は通る
- **背面での作業:** 0.6.4.22で，ウィンドウが別のSpaceに切り替わった後にagentのページが絞られる不具合を直した．agentのタスクの実行中はスリープしない．agentのSpaceは30分コマンドが無いと閉じる．CLIはアプリを起動できる
- **snapshot:** ページにスクリプトを入れるのではなく，エンジンの中で作る．文書は別オリジンのiframeとopenのshadow rootの例を示し，「統制した場合」の結果だとする
- **ログイン:** 初回の取り込みは，Chromeのタブ・ブックマーク・パスワード・拡張・cookie・profileを写す（Arcを含む他のブラウザも取り込み元に挙がっている）．文書は，取り込みは両方のブラウザのセッションを継続して同期しないと書く．再取り込みのたびに新しいprofileができる
- **計測値:** READMEは31課題で47〜63%速いとする．計測は提供元によるもので，第三者の再現は見つけていない

## 6. 核となる仕組み（`docs/native-bindings-api.md`から）

agentではなくブラウザが，次のものを持つ．

- **1つのprofileに結び付いたタスクの作業場:** `createTaskSpace(name, profileId)`が，そのprofileの中にagentが所有する作業場を作る
- **作業場ごとの所有者:** `ownership`は`agent`か`user`である．`claimTaskSpace`はuserの作業場を引き取れるが，文書は，呼ぶ側が先にuserの承認を得る必要があると書く
- **主導権の状態機械:**

  ```
  agentが操作中 ──handOffTaskSpace()───► userが操作中（agentの呼び出しはブラウザが拒否）
  agentが操作中 ◄──takeOverTaskSpace()── userが操作中
  agentが操作中 ──completeTaskSpace()──► 作業場はuserの所有として残る
  agentが操作中 ──closeTaskSpace()─────► 作業場とタブを消す
  ```

- **CDPの関門:** `sendCDPMessage`は，選んだ作業場の所有者がagentのときだけ送る．userに渡している間は，タブの作成・一覧・snapshot・生のCDPをブラウザが拒否する
- **進捗の表示:** `setAgentTaskState(text)`がagentの作業内容を表示する

エンジン内のsnapshotとJavaScriptのランタイムは，この核の周りの工夫であり，核ではない．

## 7. Araratへの当てはめ

ego liteのSpaceはArcのspaceではない．Araratでは，Arcのspaceの中に置くagentのタスクに当たる．

```
Araratのウィンドウ
├─ space「研究」（profile: 仕事）           ← Arcのspace．profileに結び付く
│  ├─ Pinned，Favorites
│  ├─ Today（ownerのタブ）
│  └─ agentのタスク「投稿状況の確認」（所有: agent）   ← ego liteのSpace
│     ├─ p1
│     └─ p2
└─ space「個人」（profile: 個人）
   └─ Today
```

spaceはそれぞれprofileに属するので，spaceを選べばagentにprofileを1つだけ渡すことになる．ego liteではこれは省略できる引数である．

ownerの操作の流れを守る不変条件: agentは，ウィンドウの選択，focus，ownerのToday，表示中のspaceを動かさない．

**既存の規則で守れるもの**

- 選択（§5.1）: 背面のOpenには選択の印を付けない．Engineが起こしたstripは，状態を更新しても選択を変えない．ウィンドウが表示中でないspaceの選択は記録しない．agentのタスクのタブはこれらの経路を通す
- 変更の前に1か所で許否を決める関門．privateの作業場が持つ（§5.3）．agentの所有をその条件に1つ足す
- ウィンドウの中でprofileごとに1つのChromeの`Browser`（§4.6）

**未確定のもの**

- **タブの作成:** `core/ararat-core/src/live.rs`の`adopt`は，itemの無いタブを表示中のspaceのTodayの末尾に置く．agentが生のCDPで作ったタブは，ownerのTodayに入ってしまう．agentのタブはcoreのコマンドで作り，採用の規則が飛ばすよう印を付ける必要がある
- **CDPの関門:** pinのChromiumの`content::DevToolsManagerDelegate`には，`AllowInspectingTarget`・`HandleCommand`・`ClientAttached`・`RemoteDebuggingTargets`がある．agentが所有するタブだけを見せることと，cookieの読み出しを拒否することは，ここで作れる見込みである．何も作っておらず，ビルドもしていない
- **表示していないページの描画:** Araratは表示していない`WebContents`をhiddenにする（§4.6）．`WebContents::IncrementCapturerCount`はhiddenの`WebContents`に描画を続けさせる．ego liteの更新履歴は，agentが作業場にいる間「active page capture」を保つと書いており，同じ仕組みかもしれない（推測）．電力を使う
- **表示していないページへの入力:** AraratのChromium 157での作業では，rendererのwidgetにfocusが無いと，IMEの変換と確定が捨てられた．表示していないagentのページに日本語を入力できるかは確かめる必要がある

**難しいもの**

- **送信前の確認:** フォームの送信とPOSTの遷移は捉えられるが，ページのスクリプトの`fetch`は一般には捉えられない
- **権限:** 許可したオリジンの中では，agentはownerのcookieで動く．cookieはタブの所有者ではなく，オリジンごとに付くためである

## 8. Araratで差が出うる点（未確認）

どれも，§4のブラウザに無いとは確かめていない．まず各ブラウザのソースで確かめる必要がある（Arx・Flecha・BrowserOS・Yabはソースが公開されている）．

- agentは背面のタスクで作業し，ウィンドウの選択とfocusを奪わない．BrowserOSのキャプションには，agentがグループを開いて選択するとある
- 複数のagentのタスクが同時に動く
- Arcのspaceとprofileの結び付きによって，タスクごとにprofileを1つにする
- 所有者の状態機械を，agentへの指示ではなく，ブラウザがCDPの関門で強制する
- 受け渡しと引き取りが，Arcの操作の流れのままサイドバーで行える

## 9. 端から端まで動く最小の版と，その後の層

1. 所有者つきのagentのタスクをcoreに足し，サイドバーに表示する．agentのタブはcoreのコマンドで作る．CDPの接続先はタスクのタブだけに絞る
2. focusを奪わない通知とともに，受け渡しと引き取りを入れる
3. 表示していないagentのページの描画と入力を扱う
4. タスクごとのオリジンの許可リスト，履歴とautofillからのagentのタブの除外，送信前の確認を入れる

## 10. ownerの判断が必要な点

- **接続の形:** (a) CDP互換の接続先．タブの作成と`Target.*`の命令を除けば，agent-browserとbrowser-harnessがそのまま使える．(b) ego liteのように，明示のタスクのAPI（作成，受け渡し，引き取り）を持ち，その中でCDPを通す．(c) Arx・BrowserOS・FlechaのようにMCPサーバにする．推す案は(b)で，タスクごとにCDPの接続先を発行し，既存のCDPの道具が1つのタスクの中で使えるようにする（未確認）
- **コードの再利用:** `AGENTS.md`（「Other projects」）は，ライセンスが許す範囲で再利用を認め，そのprojectのLICENSEとNOTICEを`third_party/<project>/`に置くことを求める．候補はArx（GPL-3.0），Flecha（MIT），Yab（Apache-2.0），ego liteのランタイム（MIT）である．BrowserOSはAGPL-3.0で，GPL-3.0の§13により組み合わせられるが，その部分にはAGPLの条件が付く．ego liteのアプリは解析しない
- **agentのタスクの保存と同期:** 再起動の後に残すか，同期するか．Yabはagentのタブを同期しない
- **作業の順序:** 日常的に使うには，先に更新の経路とURLの評判の確認が必要であり（§4.9），Arcは2026-12-22に止まる

## 11. 確かめていないこと

- ego liteは入れていない．Arcからの取り込みの中身，アプリがアイドルで終了するか，速度の主張は確かめていない
- §7のChromiumのフックは，ソースで存在を確かめただけで，ビルドしていない
- Arx・Flecha・BrowserOS・Yabのコードは読んでいない
- 特許は確かめていない

## 出典

英語版の「Sources」と同じ．
