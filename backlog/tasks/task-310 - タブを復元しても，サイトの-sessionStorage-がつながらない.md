---
id: TASK-310
title: タブを復元しても，サイトの sessionStorage がつながらない
status: Done
assignee: []
created_date: '2026-12-28T15:49:34Z'
updated_date: '2026-12-29T02:44:03Z'
labels: []
dependencies: []
priority: low
ordinal: 316000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-307 のレビュー（reports/session-cookies-review-final.txt）から．前からある．Ararat のタブの復元は，前の保存の領域（session storage namespace）につなぎ直さないので，sessionStorage に状態やログインを持つサイトは，開き直した後に続かない．Chrome の復元ではつながる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Restore windows and tabs で開き直したタブで，sessionStorage が前のまま読める
- [x] #2 別のタブと混ざらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（session-storage，medium）に出した．0.0.16 には入れない

2026-12-29: 決定: persistent ID は Chromium 側の既存の履歴ファイルに置く（DB と同期は変えない）．残すのは復元されるタブ（休止中を含む）だけで，Archive と閉じたタブは今と同じく消す．消すかどうかの大元は TASK-307 と同じ判定．閲覧データの消去が休止中の領域に届かない形では出さない

2026-12-29: 約 440 行になるので 2 つに分ける．310a（保存，復元，削除，掃除．約 270 行）だけを進める．複製したタブは今と同じく空で始まる．休止中の領域にも Chromium の消去が届く事を code で確認（試験はこれから）

2026-12-29: 310a が届いた（session-storage，8dba91a53．製品 264 行．Rust 1,632 件合格）．エンジンの試験はまだ．レビュー中（session-storage-review，Claude medium）．0.0.16 のエンジンが確定した後に，chromium-build-159 で試験を流す

2026-12-29: レビューの止める指摘 1 件: ほかの Mac で Archive に移したタブを，この Mac で開き直すと，前の sessionStorage が見える（受信の時に HistoryPurge を作らないため）．session-storage-2（Codex medium）で直す．起動の遅れは，エンジンの試験の時に親が測る

2026-12-29: 直しが届いた（session-storage-2，b50966891．Rust 1,635 件合格）．受信で Archive に移った，space の削除で Archive に移った，プロファイルが変わった，の 3 つで，受信と同じ transaction で消去を予約する．戻る・進むの履歴も，この Mac で Archive に移した時と同じ範囲で消える．再レビュー中（session-storage-review-2，Claude medium）

2026-12-29: 再レビューはエンジンの試験に進んでよい（止める指摘なし）．中継の古い期待 2 件を直して合格．残り: エンジンの試験（history_files_unittests，AraratSessionStorageTest，AraratNewSessionStorageTest，content_browsertests，components_unittests），Swift，起動の遅れの計測．0.0.16 の全検査の間は重い build を流さないので，その後に行う

2026-12-29: エンジンの試験: browser 45 段階，history_files 17 件，content 32 件が合格．components_unittests を build 中．残り: 起動の遅れの計測

2026-12-29: エンジンの試験が全種類合格（browser 45 段階，content 32，components 16，history_files 17）．0.0.17 の束に入れた（f9fc18e66）．残り: 起動の遅れの計測，束の全試験，実際のアプリでの確認，全検査

2026-12-29: 実際のアプリで確認（upgrade-0017，候補 f9fc18e66）: 2 回の⌘Q の後も各タブの値だけが見え，閉じた・Archive・複製・消去・Open a new window・プライベートでは空．起動時間は 20，1,000，5,000 タブとも 0.0.16 と同じ程度（最大の差は 5,000・キャッシュなしの窓で 98 ms，ばらつきの範囲）．更新で失われたデータは無し

2026-12-29: 0.0.17 で公開（Stable，17a2ac507，build 202612290232，全検査 gate067 合格）
<!-- SECTION:NOTES:END -->
