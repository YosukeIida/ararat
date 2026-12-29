---
id: TASK-322
title: 起動の時だけ履歴を読めなかったタブが，後から開いた時に sessionStorage を失う
status: Done
assignee: []
created_date: '2026-12-29T07:22:35Z'
updated_date: '2026-12-29T18:06:11Z'
labels: []
dependencies: []
priority: low
ordinal: 328000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-314 の直しのレビュー（reports/history-cleanup-4-review-final.txt）から．0.0.17 でも同じ．起動の後に読めるようになってから開くと，戻る・進むは戻るが，sessionStorage は空で，新しい ID が前の ID を上書きする．直すなら，掃除を止めた起動の時だけ，保存済みの ID から領域を作り直す．あわせて，HistoryWatcher の起動の処理から復元までを通す自動の試験を足す（今の browser test は SessionIds と Restore を直接呼ぶので，0.0.19 の後退を見つけられなかった）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 起動の時だけ読めなかったタブを後から開いても，前の sessionStorage が戻る
- [x] #2 起動の処理を通す試験が，1 つ読めない時にほかのタブが戻らない誤りを見つける
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 実際のアプリの確認（reports/upgrade-0019b-final.txt）で，近い道が見つかった: 履歴を読めないタブを，読めるようになる前に開くと，新しい履歴が元のファイルを上書きし，戻る・進むと sessionStorage を失う．隣のタブを閉じて自動で選ばれた時も同じ．案: 読めないファイルは上書きしない（データの扱いが変わるので，別の系統のレビューを通す）

2026-12-29: レビュー 2 回（reports/unreadable-history-review-final.txt，-review-2-final.txt）の後，統合してよい．pstack/batch-020/work に合流．残り: エンジンの試験（SessionStorage 33，HistoryFiles 27）と，実際のアプリでの確認

2026-12-29: エンジンの試験に合格（HistoryFiles 27，SessionStorage ほか 58）．残り: 実際のアプリでの確認と公開

2026-12-30: 実際のアプリで確認した（reports/upgrade-0020-final.txt）．同じ URL のまま終了，移動して終了，休止して開き直し，閉じる，履歴の消去，世代ファイルの破損の全部が合格．読めないタブを閉じるか履歴を消去した時，古い sessionStorage の値は画面に戻らず，次の起動の掃除で消える（サイトデータの消去ならすぐ消える）

0.0.20-preview.1 で公開（2026-12-30）
<!-- SECTION:NOTES:END -->
