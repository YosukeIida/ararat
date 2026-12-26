# TASK-253 未登録プロファイルの削除

gate032-hand の Cara では登録中断後に README も Preferences もなく，History などが残った．Dan と Fay では履歴の印に加えて README が残った．Arc から取り込んだ Profile N では履歴の印だけが残った．いずれも New Space… から開くと削除できた．README の許可だけでは Cara を扱えないため，ファイル名の一覧を削除可否の判定から外した．

- `ProfileDeletion.confirm` は確認画面の論理 ID とローカル DB の結び付きを照合する．エンジンが削除を開始する直前に，Swift の `verifyNames` が DB 内の別名を，FFI の `begin_profile_deletion` が論理 ID を再確認する．core の `storage.rs` はトランザクション内で対象，残るプロファイル，Space とルール数を再確認して削除予定を保存する．
- 未登録の Sync-UUID と Profile N は，開く前と削除開始時に `verifyForDeletion` で User Data と直下の実体，名前の表記と別名を検査する．開く前だけ未作成を許す．登録失敗時は削除予定を保存しない．
- エンジンの `ararat_profile_deletion.mm` は `Identify` と `HasDirectoryAlias` でリンク，実際の名前，登録の重複を検査する．`TrackRemoval` は削除時にボリューム UUID，inode，作成日時を保存値と照合する．

SwiftPM は sandbox_apply で停止した．未確認の試験は PromptFixtureTests の `profileDeletion` と VM の `profiledelete`（live で Profile 2 に履歴の印を作成）．
