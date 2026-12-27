# DBかKeychainを戻したMacでの同期の再設定

## 同期前のDBを戻した場合（TASK-081）

現行のpinだけがDBに対応するレプリカを失った場合，`findMissingDatabase` と `replica_damage` が `State` を返し，「Repair Sync…」で確認を求める．版8と版12で，確認後に編集を残して作成申請まで進めることを `repair_after_restoring_a_pre_sync_database_allows_setup_and_keeps_edits` で確認した．確認前に上書きを拒む処理は残す．

版2〜11からの移行では，`legacy_sync_cleanup` を移行と同じトランザクションで保存する．片付けが失敗すれば次回の起動時に再試行する．対象は旧アカウントだけで，初回公開のバックアップとその回答を消すのは，DBと旧資格情報のパスが一致し，Sync Backups直下のUUID名のSQLiteファイルを指す場合に限る．この処理は変更していない．

## 参加の途中で鍵が戻った場合（TASK-141）

`sync_retirement` には，鍵を失ったMacが参加する際の名簿も入る．同じグループで元の端末がまだ名簿に載っている場合と，別グループへの参加で名簿が空の場合は，端末を外した証明には使えない．元のpinが戻れば，参加の確定は引き続き拒否する．

| 戻った項目 | Cancel Pairingの後 |
| --- | --- |
| groupとpin | 元の資格情報で同期を試みる．DBより新しいpinはそのまま残し，既存の復元判定に従う． |
| groupだけ | Review Replacementから端末の交換に進む． |
| pinだけ | Repair Syncで利用者に確認を求める． |

取り消し時にpinがあれば，DBに確定済みのレプリカがあり，インストール途中のレプリカがなく，候補の端末IDがDBとpinのどちらの端末IDとも異なる場合だけ，候補の `sync_pair_anchor` を消す．元のgroupとpin，未送信の編集は残る．再参加の鍵は，取り消しの記録と資格情報が一致する場合，または参加の承認待ちなら候補の端末IDが一致する場合だけ消す．取り消し中に別の鍵に替わっていれば残す．処理後はpairingの取り消し記録を消す．

実際のKeychainで項目が戻る時期は未確認．Rustの試験ではメモリ上のpinを戻した．Swiftの試験は構文確認のみで，画面と中継を通す確認が残る．
