# 全画面のスライドから開く発表者窓と公開前の検査

## 発表者窓が全画面になる条件（TASK-270）

gate035-handの記録では，1920×1080の全画面から発表者窓を開くと，スライドが全画面を終了し，発表者窓が全画面になった．発表者窓の全画面を解除すると，指定した1400×820に帯の高さ48を加えた1400×868に戻った．

Chromiumの `WebContentsImpl::ShowCreatedWindow` は，ページが別の窓を重ねて利用者を欺くのを防ぐため，`ForSecurityDropFullscreen` を呼ぶ．同じ画面に窓を開く場合と表示先を判定できない場合は，スライドの全画面を解除する．Chromiumが解除を要求してからmacOSが全画面の終了を通知するまでに，Araratは新しい窓を表示できた．ChromiumとAraratには，この窓に全画面を指定する処理は見当たらなかった．macOSが表示時に全画面にしたかは未確認である．

開いた側の窓が全画面を終了する途中なら，Araratは終了通知を受けてからポップアップを表示する．緑のボタンで全画面にした同じ画面では，Chromiumの `BrowserWebContentsDelegate::AddNewContents` が従来どおりタブを開く．

## 2画面での表示先

Window Managementの権限がなければ，Chromiumの `AdjustWindowRectForDisplay` はスライドの画面に窓を収める．権限があれば指定矩形と最も重なる画面を選ぶ．幅と高さだけを指定した今回の例では，原点が（0，0）なので通常は主画面になる．別の画面に開くと判定できればスライドの全画面を維持できる．

Araratの `PopupHost.create` は座標をAppKitに変換し，矩形の左下を含む画面を選ぶ．`LittleWindowController.clampedFrame` は帯を加えた矩形と最初に交差する画面の表示領域に窓を収める．画面の境界をまたぐ場合は表示先が変わり得る．

## 検査が停止した箇所

gate035-handの `check/one` にあるC1の2回分とC2の1回分で，次の結果が共通していた．

- `copy-menu` では1回目の画像が一致した．2回目も右クリックはページに届いたが，メニューの追跡回数は0だった．Chromiumはメニューを閉じる処理を非同期で実行し，処理中は次の表示要求を無視する．当時のログには閉じた時刻がなく，競合したかは未確定である．検査ではAppKitの追跡終了とChromiumの `IsShowingContextMenu()` がfalseになるのを待つ．
- `dialogs` では「戻る」に成功した後，phase 104で警告がキーウィンドウになるのを待ち続けた．Araratにはキーウィンドウがあったが，ログからは親窓と同一かを判定できない．検査では親窓か警告がキーウィンドウで，ボタンの中心に警告が最前面で表示されている場合にクリックする．「続行」後も遷移先のURLとタイトルを確認する．

HTTP警告の幅は変更していない．`AskBeforeHttpDialogController` が固定幅を指定し，`DialogClientView` はその幅から最小サイズを決める．記録1-30と1-54での幅は512だった．これより狭いPeekや分割では，位置の調整だけでは警告が収まらない．

## VMでの確認

C1とC2で `--ararat-screen=window-drag` を実行し，発表者窓のサイズ，スライドとの通信，帯のドラッグ，通常窓からの再度の表示を確認する．[VMの手順](../vm-checks.md)に従い，`--ararat-check=copy-menu` の33件と，`--ararat-screen=dialogs` の `permission_position` 以降を含む11件がすべて成功することを確認する．
