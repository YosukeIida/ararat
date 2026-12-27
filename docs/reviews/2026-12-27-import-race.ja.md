# TASK-078 同期中の Arc の再取り込み

`c48720fb` の 2 台の試験で，A が Arc から取り込んだ `tab-spec` を `Edited` に改名し，`pin-work` に移動して送信した．B が受信前に同じデータを取り込むと，同期後の名前と親は `Spec (renamed)` と `folder-docs` に戻った．B が受信を済ませてから無条件に取り込んでも同じ結果になった．既存の項目にも Arc の値を書き込むため，受信だけでは編集を保護できない．

設定とコマンドバーは初回案内と同じ `OnboardingModel` を使う．Workspace の取り込み直前に今回の受信が `current` になるのを最長 10 秒待つ．受信後は書き込みと同じロック内でスペースと項目の ID を照合する．重複または受信未完了の場合は，Import Anyway を選ぶまで書き込まない．同期の世代の規則は変えていない．相手がまだ送信していない変更や，受信後に初めて中継に届いた変更は検出できない．

Rust の試験は `sync_reimport` と `sync_check` にある．Swift の `arcImportWaitsForChangesAndAsksBeforeRiskingEdits` は sandbox 内で SwiftPM が起動できず未実行である．
