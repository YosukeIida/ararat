# TASK-246 利用時刻と同期の差分判定

基準は c8e32cce．時刻の扱いは [同期仕様の自動アーカイブ](../sync-protocol.ja.md) に従う．

| last_selected の書き込み経路 | 時刻の由来 |
| --- | --- |
| edit.rs，live.rs のタブ作成・複製，Today への移動，分割の操作，選択・選択解除，復元，Clear Today の取り消し | Mac の lifecycle_time または呼び出し側の時刻 |
| replica.rs の activate → keep_open_pages → recreate_sync_page | Mac の実時刻．ウィンドウとタブの状態変更にも同じ時刻を使う |
| auto_archive の初期値と refresh_selected_today | archive_time が返す補正時刻．同期中で取得待ちならタイマーは待機する |
| Arc の取り込み | Arc の利用時刻，欠落時は Mac の取り込み時刻．取り込み時点からの経過分を維持する |
| 旧同期の capture_edits（ピン留め・保存 URL も対象）と回収 | 連続時計で補正．取得前は Stamp に記録し，連続時計の記録がない値は中継の分を上限とする |
| 初回の同期・参加，受信・再読み込み | 初回は既存値を引き継ぐ．受信時は共有値を反映し，未来の値については利用可能な過去の値を探す |

store.rs の note_owner_edit は利用時刻を対象外とする．木の修復時の保護は repaired_today に書く．

v2 の write_at は SQLite に端末時刻を保存し，changes は補正前の分が同じなら編集を省いていた．2 日遅れた Mac で前回の利用から 2 日後に再利用すると，相手の分は 29933333 のままで，期待値 29936213 に更新されなかった．送信前の settle_captures は省かれた編集を補正できない．

中継時刻が分かる場合は保存と差分判定の前に補正する．取得前は同じ分の明示的な利用記録も連続時計とともに保存する．試験は sync_activity_clock.rs にある．random_edits の最終比較前は，利用時刻だけの送信間隔に合わせて試験時計を 5 分進める．報告された各乱数の種でどの操作が最後に書いたかは，コアの再現試験だけでは特定できない．
