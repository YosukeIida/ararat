# TASK-273 プロファイル削除中の強制終了

確認後に workspace の `beginProfileDeletion` が保存されるまでは，削除を再開しない．Local State の身元情報だけではキャンセルと強制終了を区別できない．プロファイルは設定に残り，再度削除できるため，起動時の通知は追加しない．

ディレクトリ削除直後は，Local State に Chromium の登録と `marked: false` が残る場合がある．`PreProfileInit` で作成を禁止しても，再開時に `advance` が削除ヘルパーに一度だけ作成を許可すると，`FinishDeletingProfile` → `LoadProfileByPath` → `CreateProfileAsync` が同名のディレクトリを作る．元の身元と一致した場合にだけ許可すると，消失時は Chromium が読み込み失敗時の経路で登録を解除する．既に作り直されたディレクトリには利用者のデータがないと断定できないため，従来どおり確認を求める．

`profiledelete` の `removed` は Default のディレクトリ削除成功直後に SIGKILL する．`verify` は起動前にディレクトリの消失，登録の残存，`marked: false`，workspace の削除待ちを確認し，自動完了後に設定から Profile 3 を削除する．repo 外の `design/vm/guest-exitchecks.sh` の `run_profiledelete` で `unregistered` と `finished` の間に `removed` を追加して実行する．VM での動作は未確認．
