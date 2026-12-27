# 閉じる確認中の ⌘W と Chromium の新しいタブのページ

## TASK-278

Today の A，B を順に選んで B を閉じると，core は Chromium の返事より先に A を選択する．この間にもう一度選択中のタブを閉じると，B の確認で「残る」を選んでも，A は Archive に残る．この順序を `Live::archive` と `Live::cancel_close` で再現した．

`ARWindowHost` の閉じる処理のうち，開始時に `NeedToFireBeforeUnload()` が真で，まだ `BeforeUnloadFired` が届いていないものがあれば，その窓の `closeSelected()` を受け取って終了する．キャンセルまたはタブの削除で閉じる処理も一覧から外れる．通常の unload だけを待つタブは対象外で，TASK-196 の時間切れの判定は Chromium に任せる．

エンジンの再ビルド後に VM の `screen-today` で，確認中の再入力で隣の選択が残ること，「残る」の後で再び確認が出ること，両方の行が残ることを確認する．
