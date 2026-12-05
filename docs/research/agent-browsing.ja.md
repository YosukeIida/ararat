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

Meridianの掲載先は503を返した．Yabの行はAraratの過去の調査による．Arx・Flecha・BrowserOS・Yabのソース調査は§8に示す．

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

## 8. agentによるブラウザ操作と受け渡しのソース調査

表の根拠は末尾に示すコミットのソースである．ego liteはブラウザが非公開のため，公開文書を根拠とした．コードの構造や文書から推測した箇所には「推測」と記す．製品を起動しての確認は行っていない．

| ブラウザ | 選択とフォーカス | タスクの並行実行 | 引き取りと返却 | 操作できる範囲 | 接続方法 |
|---|---|---|---|---|---|
| Arx | 通常のタブは既定で背面に開く．タブやspaceの明示的な選択，ウィンドウのフォーカス指定は表示を変える | 複数のクライアントが接続でき，要求も重なりうる．サインイン中のロックはアプリ全体に及ぶ | サイドバーで選択するとユーザーのタブになる．StopとResumeはクライアント単位．サインインには専用の承認と再開の手順がある | クライアントごとに操作の種類とprofile・space・タブを許可する．通常のagentタブは行き先のspaceの未固定タブに入る | 標準入出力のMCPヘルパーからローカルのUnixソケット |
| Flecha | 既定で前面に開く．背面も指定できる．画面の撮影や一部の入力は，背面で開いたタブも選択する | 複数の要求が重なりうる（推測）．同じブラウザとサイドバーの作業表示を共有する．独立したタスクの並行実行は未確認 | 作業を表示する．ツールの振り分けには引き取り時の操作制限が見当たらない | 共通のトークンで通常のSpacesのタブに届く．cookieを分けたSpaceのタブも対象 | ローカルのHTTP MCPからネイティブメッセージング経由で拡張機能へ．拡張機能の内部でタブ単位のCDPを使う |
| BrowserOS（neo） | MCPの`tabs new`とSDKの`context.newPage`は背面に開く．ユーザーがCockpitのTake overを押すと対象を前面に出す | 複数のセッションを持ち，タスクごとにページの所属とタブグループを記録する | Cockpitとページ上のバーは返却時にヘルプ要求を解決する．SDKのホスト側にはタブのロックがある．MCPの作業中表示には操作の中断と次の1回の拒否がある | 対象を指定するMCP経路でprofileとブラウザコンテキストを固定し，ウィンドウも指定できる．グループの所属はタスク単位で記録する | ループバックのHTTP MCP．ブラウザ操作ツールと，CDPも扱うPlaywright SDKの経路がある |
| Yab | MCPの`open`は選択を変えない．明示的な`show`ではspaceを切り替えて表示できる | 外部クライアントの接続ごとにセッションを作り，開いたagentタブにセッションを記録する | ユーザーのページ入力やTake Overで，タブの操作権を要する要求を止める．Hand Backで再開する | サブagentと外から見えないタスクの操作は自分のタブに限る．ローカルagentはspaceのログインを選べ，ブラウザの許可規則に従ってユーザーのタブも借りられる | 標準入出力の`yab mcp`から同一ユーザーのUnixソケット |
| ego lite（公開文書） | 提供元によるとユーザーはagentの作業中もブラウズできる．フォーカスを保持する条件は未確認 | profileをまたいで別々のSpaceで並行作業できると文書にある | ネイティブAPIの文書では，タスクのSpaceをユーザーとagentの間で受け渡し，ユーザーの操作中はタスクの要求やCDPを拒否する．完了したSpaceはユーザーのもとに残る | タスクのSpaceは既存のprofileを1つ使う．同じprofile内ではログインを共有する．一部の生のCDP命令はさらに広い範囲に及ぶ（§5） | CLIの`ego-browser`からネイティブのNode bindingsへ．CDPでは対象のタスクを選ぶ |

### Arx

MCPの引数`focus`の既定値はfalseである．Arxは，`focus:true`を指定し，作成完了時にも要求時点の選択状態が保たれている場合に，新しいタブを選択する．タブは指定先のspaceの未固定タブの末尾に入る．既存タブの選択，spaceの切り替え，ウィンドウのフォーカスにはそれぞれ専用の命令がある． [`AutomationTools.swift:695-705`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/AutomationTools.swift#L695-L705) [`AutomationCommands.swift:112-127`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationCommands.swift#L112-L127) [`AutomationCommands.swift:171-202`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationCommands.swift#L171-L202) [`AutomationManagement.swift:244-249`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationManagement.swift#L244-L249) [`AutomationManagement.swift:303-309`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationManagement.swift#L303-L309)

標準入出力のヘルパーはUnixソケットでアプリに要求を渡す．アプリは複数の接続を持ち，ページの作業表示は別のクライアントからの要求も含めて並行中の要求を記録する．付与された権限は操作の種類とprofile・space・タブを指定する．タブ単位ではタブの置き場所も照合する．サインインの要求は開いている文書のオリジンと照合する．通常の操作に適用するタスク単位のオリジン許可リストは，権限の検査に見当たらなかった． [`BrowserMCPServer.swift:82-98`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/BrowserMCPServer.swift#L82-L98) [`AutomationGateway.swift:485-503`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/AutomationGateway.swift#L485-L503) [`LocalAutomationSocket.swift:66-100`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserAutomationClient/LocalAutomationSocket.swift#L66-L100) [`AutomationPresence.swift:95-155`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationPresence.swift#L95-L155) [`BrowserAutomation.swift:406-412`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/core/Sources/BrowserCore/BrowserAutomation.swift#L406-L412) [`BrowserAutomation.swift:1167-1223`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/core/Sources/BrowserCore/BrowserAutomation.swift#L1167-L1223) [`AutomationSignIn.swift:424-443`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L424-L443) [`AutomationState.swift:956-984`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationState.swift#L956-L984)

ユーザーがサイドバーでagentタブを選ぶと，Arxはタブのagentの印を外し，自動整理の対象から外す．クライアントがそのタブを操作できるかは，引き続き付与された権限で決まる．StopとResumeは，そのクライアントの権限をタブ全体で止めたり戻したりする．サインインの場合は，ユーザーの承認でアプリ全体のMCP操作をロックし，進行中の要求を取り消す．ユーザーが再開すると，保持されたクライアントは新しい権限で接続し直す． [`AgentTabTidying.swift:116-130`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AgentTabTidying.swift#L116-L130) [`AgentTabTidying.swift:451-466`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AgentTabTidying.swift#L451-L466) [`BrowserAutomation.swift:363-403`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/BrowserAutomation.swift#L363-L403) [`AutomationSignIn.swift:43-91`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L43-L91) [`AutomationSignIn.swift:140-147`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L140-L147) [`AutomationSignIn.swift:176-209`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L176-L209)

### Flecha

ネイティブホストはトークン付きのHTTP MCPを受け付け，要求に番号を付けて拡張機能へ渡す．要求ごとにHTTPトランスポートと返答待ちの記録を持つため，要求は重なりうる（推測）．サイドバーは直近の操作を保持し，対象のタブに短時間の作業中表示を出す．ツールの振り分けにはタスクの識別子も受け渡しの状態も無い． [`agentServer.ts:33-73`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/native-host/agentServer.ts#L33-L73) [`host.ts:117-144`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/native-host/host.ts#L117-L144) [`nativeHost.ts:284-324`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L284-L324) [`nativeHost.ts:564-575`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L564-L575) [`app.ts:444-455`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/ui/app.ts#L444-L455)

`open_tab`は既定で対象を選択する．`activate_tab`や，`screenshot`と一部の入力ツールが呼ぶ処理も対象を前面に出す．対象を省略すると選択中のタブを使う．ツールは通常のSpacesにあるタブのIDを受け取る．シークレットウィンドウにはMCPの窓口を作らない．cookieを分けたSpaceのタブにも，同じ窓口から届く．ツールの振り分けにはオリジンの許可リストが見当たらない． [`nativeHost.ts:292-385`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L292-L385) [`nativeHost.ts:387-435`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L387-L435) [`background.ts:232-263`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L232-L263) [`background.ts:563-567`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L563-L567) [`background.ts:1197-1212`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L1197-L1212)

### BrowserOS（neo）

調査したコミットではMCPとSDKがタブを背面に作る．§4の製品紹介にはagentがグループを開いて選択するとあり，実装と異なる．サーバはループバックでHTTP MCPを受け付け，複数のセッションを保持する．ページの所属とグループへの配置をタスクごとに記録する．対象を指定するブラウザAPIは，profileとブラウザコンテキスト，通常ウィンドウの条件を照合する．特定のウィンドウに限定することもできる．調べた検査は予約されたURL接頭辞を除外する．タスク単位のWebオリジン許可リストと，タスクのタブだけを公開するCDP接続先は未確認である． [`tabs.rs:162-179`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/browseros-mcp/src/tools/tabs.rs#L162-L179) [`context_op.rs:181-198`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-playwright/src/page/context_op.rs#L181-L198) [`main.rs:330-343`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/main.rs#L330-L343) [`mod.rs:161-169`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/http/mod.rs#L161-L169) [`manager.rs:129-140`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/sessions/manager.rs#L129-L140) [`ownership_claims.rs:64-106`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/effects/ownership_claims.rs#L64-L106) [`tab_groups.rs:763-792`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/effects/tab_groups.rs#L763-L792) [`target.rs:198-234`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/browseros-core/src/target.rs#L198-L234)

ヘルプ要求はagentの指定したページを記録する．CockpitのTake overでそのタブを前面に出し，Hand backで要求を解決する．拡張機能はページ上からも返却を受け付ける．ヘルプ待ちの間はツールの説明がagentに待機を求める．MCPの作業中表示から引き取る経路は，進行中の操作を中断し，次のページ変更を1回拒否できる．読み取りは許可する．Neo SDKのホスト側ではタブをロックしてからユーザーに操作を渡し，表示を戻してからロックを解除する．ロック中はSDKのディスパッチが対象の操作を拒否し，有効な生の`neo.cdp`も拒否する．調べたCockpitのヘルプ操作は前面化と要求解決を呼び出しており，このSDKのロックを使うかは未確認である． [`service.rs:633-672`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/service.rs#L633-L672) [`cockpit.hooks.ts:59-98`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-app/screens/cockpit/cockpit.hooks.ts#L59-L98) [`takeover.content.ts:31-70`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-app/entrypoints/takeover.content.ts#L31-L70) [`mod.rs:187-195`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/page_hold/mod.rs#L187-L195) [`mod.rs:491-524`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/page_hold/mod.rs#L491-L524) [`person_control.rs:10-33`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/guards/person_control.rs#L10-L33) [`takeovers.rs:397-424`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-takeover/src/takeovers.rs#L397-L424) [`takeovers.rs:571-586`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-takeover/src/takeovers.rs#L571-L586) [`takeover_lock.rs:57-93`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-server/src/host/takeover_lock.rs#L57-L93)

### Yab

`yab mcp`は標準入出力を読み，動作中のブラウザに要求を渡す．ブラウザはソケット接続元のUIDを照合する．外部クライアントの接続ごとにYabは別のセッションを登録する．agentタブを開く処理はタブを追加してロードを始め，選択は変えない．明示的な`show`はタブを前面に出し，spaceを切り替える場合もある．無人のタスクやサブagentには`show`を制限する． [`main.swift:31-36`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/main.swift#L31-L36) [`Mcp.swift:328-348`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Mcp.swift#L328-L348) [`Mcp.swift:714-729`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Mcp.swift#L714-L729) [`Bench.swift:295-309`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L295-L309) [`Agents.swift:921-932`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Agents.swift#L921-L932) [`Browser.swift:5689-5705`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Browser.swift#L5689-L5705) [`AgentBenchPage.swift:461-494`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBenchPage.swift#L461-L494)

タブ上の操作部とメニューにTake OverとHand Backがある．ユーザーがページをクリックしたりキーを押したりしても引き取れる．Yabは引き取り中のタブIDを記録し，操作権の検査を通る要求を，返却でそのIDを除くまで拒否する．ユーザーへのヘルプ要求には専用の待機状態がある． [`AgentDock.swift:414-431`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentDock.swift#L414-L431) [`AgentDock.swift:677-697`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentDock.swift#L677-L697) [`AgentFace.swift:120-165`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentFace.swift#L120-L165) [`AgentBench.swift:246-275`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBench.swift#L246-L275)

外部agentはタブを開くたびにspaceを指定できる．指定がなければYabは対象サイトですでにログインしているspaceを探す．タブは選ばれたspaceのWebサイトデータを使う．Yabはプライベートタブを対象から外し，ユーザーのタブ，サブagent，外から見えないタスクには追加の条件を課す．別のassistant向けの権限設定では1つのspaceに限定できる．ブラウザの操作要求はタブIDを使う．ローカルのMCPセッションをタスク単位で縛るオリジン許可リストは未確認である．Yabは同期するタブの一覧からagentタブを除く． [`Bench.swift:607-626`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L607-L626) [`Bench.swift:2619-2651`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L2619-L2651) [`Browser.swift:5692-5705`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Browser.swift#L5692-L5705) [`AgentBench.swift:251-311`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBench.swift#L251-L311) [`AssistantTabSpace.swift:4-19`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AssistantTabSpace.swift#L4-L19) [`SyncCenter.swift:2055-2061`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/SyncCenter.swift#L2055-L2061)

### ego lite

公開文書による推測．CLIの実行中は数値IDでタスクのSpaceを選ぶ．Spaceは作成時に選んだprofileを使う．ユーザーへの受け渡し中はタブの一覧，スナップショット，生のCDPなどを拒否する．引き取りでagentに操作を戻し，完了したSpaceはユーザーの所有で開いたまま残す．提供元は，ユーザーがSpaceを見たり引き取ったりする間も他のSpaceのタスクが動くと説明している．フォーカスと操作制限の根拠はいずれも公開文書である． [`native-bindings-api.md:16-61`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L16-L61) [`native-bindings-api.md:470-496`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L470-L496) [`native-bindings-api.md:601-651`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L601-L651) [`native-bindings-api.md:701-709`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L701-L709) [Space](https://lite.ego.app/document/en/docs/space). [Run tasks with multiple Profiles](https://lite.ego.app/document/en/docs/multiple-profiles).

背面でのタブ作成，agentの作業の並行実行，ユーザーによる引き取りにはそれぞれ先例がある．Araratの案では，agentの作業中を通じてユーザーの選択を保ち，各タスクをArc風のspaceとprofile1つに収め，一時的な操作権の切り替えをタスクのCDP接続先で強制し，サイドバーから引き取りと返却を行う．負荷がかかったときのフォーカスの挙動と，これらの条件をすべて満たす出荷済みの製品の有無は未確認である．

調査したコミットとルートのライセンスファイルを以下に示す．

- Arx [`c00f4c1fb485ebc434624be1656b004408ca7752`](https://github.com/CaptureContext/arx-browser/tree/c00f4c1fb485ebc434624be1656b004408ca7752) ([GPL-3.0](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/LICENSE)).
- Flecha [`368d778a9629413e2dbf07377b06c57ff2006a39`](https://github.com/lucianodiisouza/flecha-browser/tree/368d778a9629413e2dbf07377b06c57ff2006a39) ([MIT](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/LICENSE)).
- BrowserOS [`86d302c2e29ab92c55bcf65012d4d8193465b41d`](https://github.com/browseros-ai/BrowserOS/tree/86d302c2e29ab92c55bcf65012d4d8193465b41d) ([AGPL-3.0](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/LICENSE)).
- Yab [`4453fc9ef3b91d786efefb59c189e1e6661578c1`](https://github.com/yetanotherbrowser/yab/tree/4453fc9ef3b91d786efefb59c189e1e6661578c1) ([Apache-2.0](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/LICENSE)).
- ego lite [`1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`](https://github.com/citrolabs/ego-lite/tree/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9) ([MIT](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/LICENSE)（公開リポジトリ）).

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
- §8のソース調査では，製品をビルド・起動しての動作確認は行っていない
- 特許は確かめていない

## 出典

英語版の「Sources」と同じ．
