# 機能仕様　サイドバーの状態とウインドウ

**ブランチ**　`docs/sidebar-state-flow`

**作成日**　2026-12-13

**状態**　草案

**対象**　通常ウインドウでの操作をU20のBの原画19枚，確認表21行と照合する．

## 利用場面と受け入れ条件

### 利用場面1　ページを広く使う（優先度 P1）

ページを広げたままタブを選びたい．選択中のタブがある場合とない場合を別々に試す．

新しい窓で幅を173 ptから164 pt，500 ptに変える．200 ptでReload，232 ptでToggle Sidebarが現れる．窓を非アクティブにすると信号ボタンだけが灰色になる．
⌘Sで隠し，左端でポインタを止める．ページに重なったパネルはメニューの操作中も残る．閉じて離れるとパネルが消え，ページの幅は変わらない．
窓とページのそれぞれで全画面表示にしてから戻る．左端からパネルが現れるのは窓の全画面表示だけである．どちらも元の表示に戻る．
タブを選ばずに隠すとパネルが残り，カードにキー操作が2つ出る．片方の割り当てを外すともう一方だけが残る．

### 利用場面2　タブを整理する（優先度 P1）

タブを放す前に移動先を確かめたい．同じプロファイルのスペース2つと，別のプロファイルのスペース1つを使う．

Todayの行をフォルダの2階層にわたってドラッグする．閉じたフォルダで止め，一度離れてから同じ操作で中に落とす．挿入線，閉じ直す動きと移動後の順序を確認する．
お気に入りの空き枠とドックの2か所を試す．別プロファイルだけが拒否する．Escで中止すると元の行が残る．
ページの半分に落とし，両ペインを順に選んで境界を動かす．ホスト名，行の区切りと枠を照合する．上下に並べてペインを追加し，別の窓で1枚開く．最初の窓を選び直すとページが戻る．
行，フォルダ，ドックでメニューを開く．フォルダの削除を取り消すと中身が残る．ツールチップ上でキーを押し，メニューを開くと表示が消えることを確かめる．
スワイプを途中で戻して放す．次は半分を越えて止めて放し，移動先の選択とお気に入りを確認する．最後のスペースを越えて引き，作成を取り消して＋から開き直す．名前を入力し，失敗後に再試行すると新しいスペースが開く．

### 利用場面3　記録を戻す，消す（優先度 P2）

検索結果が空の場合と削除に失敗した場合を見分けたい．同じプロファイルの窓2つと別のプロファイルの窓1つで試す．

LibraryでタイトルとURLを検索し，該当のない語を入力してから消す．1行を復元し，移動先と選択を確認する．Clear Archive…を一度取り消し，次に確定すると一覧が空になる．
履歴の削除に失敗したとき，再試行中と成功後に対象の窓を両方確認する．次の失敗で警告を閉じ，自動再試行に失敗させてから新たな削除に失敗させる．新たな失敗でだけ警告が戻り，対象の2窓を合わせて再び1回読み上げる．

### 境界条件

空の選択を記憶していた場合は別のタブを読み込まない．ページも画像もなければPage unavailableと表示する．復元先が使えなければ元のToday，次に同じプロファイルの復元可能なTodayを試す．どちらも使えなければ記録を残す．廃止したプロファイルから戻すときは移動先を選ぶ．非表示のときに⇧⌘LでLibraryを開くと一時的に固定する．⌘Sで変更しなければ閉じたときに隠れる．

## Screens（画面）

| 画面 | 利用場面 | 表示状態 | Mock |
|---|---|---|---|
| B-WindowStates | 1 | 幅の上下限，非アクティブ，700 pt | [mock](mock/index.html#Default) |
| B-Floating / B-FloatingDark | 1 | 非表示，マウス押下中，メニュー，ダーク | [mock](mock/index.html#Floating) |
| B-FloatingDark | 1 | ダーク | [mock](mock/index.html#Night) |
| B-FloatingMotion | 1 | 待機，出現，退避，視差効果を減らす | [mock](mock/index.html#Hidden) |
| B-FloatingMotion | 1 | 視差効果を減らす | [mock](mock/index.html#Reduced) |
| B-Fullscreen | 1 | 窓，左端，動画 | [mock](mock/index.html#Browser) |
| B-Fullscreen | 1 | 動画 | [mock](mock/index.html#Video) |
| B-NoTab | 1 | キー表示，未割り当て，浮動 | [mock](mock/index.html#Empty) |
| B-NoTab | 1 | 未割り当て | [mock](mock/index.html#Unbound) |
| B-SpacePaging | 2 | スワイプ，反転，Archive，末尾の＋ | [mock](mock/index.html#First) |
| B-CreateSpace / B-CreateSpaceStates | 2 | 空欄，入力，作成中，失敗，再試行，ダーク | [mock](mock/index.html#Start) |
| B-CreateSpaceStates | 2 | ダーク | [mock](mock/index.html#NightStart) |
| B-Drag | 2 | 挿入線，フォルダ，タイル，拒否，ダーク | [mock](mock/index.html#Press) |
| B-Drag | 2 | ダーク | [mock](mock/index.html#DarkPress) |
| B-DragPage | 2 | 原画のフォルダ挿入，確認表のページ分割 | [mock](mock/index.html#DragPage) |
| B-DragPage | 2 | 原画のフォルダ挿入 | [mock](mock/index.html#Inside) |
| B-Split / B-SplitStates | 2 | 選択，幅変更，上下分割，別の窓，表示不能 | [mock](mock/index.html#Pair) |
| B-SplitStates | 2 | 別の窓 | [mock](mock/index.html#Remote) |
| B-SplitStates | 2 | 表示不能 | [mock](mock/index.html#Missing) |
| B-Menus | 2 | 行，移動，フォルダ，ドック，無効，ダーク | [mock](mock/index.html#Rows) |
| B-Menus | 2 | 無効 | [mock](mock/index.html#SingleSpace) |
| B-Menus | 2 | ダーク | [mock](mock/index.html#DarkRows) |
| B-Tooltips | 2 | ホバー，キー押下，改名，ダーク | [mock](mock/index.html#Tips) |
| B-Tooltips | 2 | ダーク | [mock](mock/index.html#DarkTips) |
| B-Library / B-LibraryStates | 3 | 絞り込み，空，復元，確認，狭い窓，浮動，ダーク | [mock](mock/index.html#Browse) |
| B-LibraryStates | 3 | 狭い窓 | [mock](mock/index.html#SmallLibrary) |
| B-LibraryStates | 3 | 浮動 | [mock](mock/index.html#FloatArchive) |
| B-LibraryStates | 3 | ダーク | [mock](mock/index.html#DarkBrowse) |
| B-History / B-HistoryStates | 3 | 検索，空，閉じる，再試行，プロファイル，ダーク | [mock](mock/index.html#History) |
| B-HistoryStates | 3 | 空 | [mock](mock/index.html#EmptyHistory) |
| B-HistoryStates | 3 | プロファイル | [mock](mock/index.html#ProfileWindows) |
| B-HistoryStates | 3 | ダーク | [mock](mock/index.html#DarkFailure) |
| B-LibraryStates | 3 | 廃止したプロファイルからの復元先 | [mock](mock/index.html#Retired) |

## 2026-12-14 owner 決定（design の推奨）

3件とも現行動作を維持する．

| ID | 画面 | U20との違い | 決定 | 要件 |
|---|---|---|---|---|
| SQ-1 | [Enter fullscreen › Browser fullscreen · engine hint](mock/index.html#Full)<br>[Enter fullscreen › Browser edge reveal](mock/index.html#FullEdge) | B-Fullscreenではページだけに案内が出る． | 窓でもページでも，全画面表示の開始時にエンジンがEsc長押しの案内を出す．左端からパネルを開いても案内を繰り返さない． | FR-002 |
| SQ-2 | [Reveal the sidebar › Look tint · 5 pt inset](mock/index.html#Floating)<br>[Reveal the sidebar › Dark panel](mock/index.html#NightFloat) | B-Floatingの浮動パネルは灰色である． | 浮動パネルにも固定時と同じLookを使う．モックでは青緑のLookと，Look未設定のダーク表示を示す． | FR-002 |
| SQ-3 | [Find an archived tab › Archive · 417 pt](mock/index.html#Archive)<br>[Resize a window › Narrow list · 350 pt](mock/index.html#SmallLibrary) | 原画では高さ900 ptの中で高さ32 ptのボタンが上から856 ptにあり，下端に12 pt残る．現行ではこの余白がドックの上にある． | §7の意匠上の寸法として12 ptを保つ．B-LibraryStatesの撮影結果と[対応表](../../docs/research/mock-values.json)では，下端から53 ptのうちドックが41 ptを占める． | FR-007 |

## 要件

### 機能要件

- **FR-001** 表示を固定するときはページに240 pt以上，右端に10 ptを残す．隠したときの窓の最小幅は260 ptとする．非アクティブでもLookを保つ．
- **FR-002** 操作中の窓の高さの範囲で，左端から内側5 pt，外側250 ptまでに約150 ms留まると，上下左に5 pt空けてパネルが出る．浮動パネルは固定時と同じLookを使う．パネルの右72 pt，窓の左250 ptを越えるか，窓の上に出ると隠す．メニュー操作中は残す．境界を左から81 pt未満まで引くと隠す．未選択ならパネルを出し続け，New TabとOpen Libraryのうち割り当てのあるキーを示す．窓とページのどちらも全画面表示の開始時にEsc長押しの案内を出す．ページの全画面表示では窓の操作部を隠す．
- **FR-003** 3 ptでドラッグを始める．元の行に色を残し，複製には操作ボタンを出さず，その手前に挿入線を引く．600 msでフォルダを開く．拒否するセルの不透明度は35%とし，拒否時とEscでは100 msで複製を戻す．
- **FR-004** ヘッダーを共有し，フォーカスとともに2 ptの枠と行内の選択を動かす．間隔を10 pt空け，狭い窓ではペインを縮める．ドラッグ中は枠を動かし，境界を放したときにページの寸法を反映する．既存の分割には同じ軸で追加し，別の窓に移っても元の配置を保つ．
- **FR-005** クリックした項目の位置にメニューを開く．使えない操作を無効にし，フォルダの削除は確認する．名前の編集中とメニュー操作中はツールチップを隠す．押しているキーをツールチップで示す．
- **FR-006** 横の移動量の半分だけ一覧とお気に入りを動かす．ヘッダーとドックの位置を保ち，ドックの選択色を徐々に移す．直前100 msの向きで，静止時は近い方に移る．末尾を越えて引くと作成画面が開く．ドックを隠し，名前を必須とし，送信中は両ボタンを無効にする．250 msでCreating…を出し，失敗時は名前を残す．
- **FR-007** Libraryか先頭を越える操作でArchiveを開く．フッターのボタンとドックの間に意匠上の余白を12 pt取る．移動後に検索欄にフォーカスし，閉じた日ごとに並べる．戻せる行は元の順序に復元し，成功後にLibraryを閉じる．プロファイルの全件削除には確認を求める．戻るボタンとEscでは変更せずに閉じる．
- **FR-008** 履歴の削除に失敗すると対象の各窓に警告を1つ出し，プロファイルごとに1回読み上げる．表示中の失敗はまとめ，読み上げを繰り返さない．警告を閉じても再試行を続け，同じ依頼の再失敗では読み上げない．別の依頼が失敗すると警告を再表示し，そのプロファイルで再び1回読み上げる．成功時は対象の警告をすべて消し，成功通知は出さない．

### 主な対象

窓ごとにスペースの選択を記憶する．各スペースはプロファイルに属し，それぞれにお気に入りがある．分割したペインは順序を保って1行に並ぶ．アーカイブの1件に複数のタブを含むことがある．履歴の削除要求とアーカイブはプロファイルごとに管理する．

## 成功条件

### 確認方法

全画面表示の解除後は2通りとも元の状態に戻る．左端のパネルの開閉でページは1 ptも動かない．
拒否されたときは1行も動かない．分割行の選択は1か所だけである．一度失敗しても作成成功時に増えるスペースは1つである．
1件を復元するとその1件だけが一覧から消える．履歴の削除に失敗すると3つの窓のうち2つに警告が出て，再試行に成功すると0件になる．

## 前提

[設計書§7](../../docs/architecture.md#7-macos-ui)と[確認表](../../docs/mock-parity.md#review-ledger)に沿って通常の窓を扱う．比較には240 pt，初回には173 ptを使う．名前，ページ，Look，失敗の順序は作例である．ダウンロードの詳細，プライベートウインドウ，共有先，キー設定は範囲外とする．Playではジェスチャーと時間経過をクリックで進める．

### 決定済みの差

§7の199行，210行，231行，237〜239行を採用する．Downloadsを含むLibraryは112＋1＋304＝417 ptで，窓が667 pt未満なら一覧だけを縮める．保存した幅を保つ．複数タブの完全削除には確認を求め，単独ならすぐ消す．失敗時は一覧を残して理由を示す．

非アクティブでもLookを保つ．再試行中も警告を残し，原画の成功表示は省く．ペイン移動に既定キーはなく，⌥⌘←/→でスペースを切り替える．分割は一軸で，11月20日の決定に従って狭いペインを許す．TodayにShare，Add Split View，Archive Tabs Below，固定行にEdit Pinned Page，作成画面に現在のプロファイルを出す．確認表のB-Menus，B-HistoryStates，B-SplitStatesを参照．

AのSQ-3に従い，空き枠があっても173pt未満では2列，173pt以上228pt未満では3列，228pt以上では4列を確保する．[幅173pt](mock/index.html#Default)でお気に入りが4件あると，1行目に3件，2行目の左端に1件が並ぶ．塗りはAのSQ-5に従い8%を保つ．視差効果を減らす設定ではパネルの移動を省き，マウスを押している間は隠さない．＋の印は末尾だけに出す．追従量75〜162 ptで環が伸び，165 ptで色が反転し，70 msで退く．
