---
id: TASK-312
title: タブを複製した時に，sessionStorage の中身も写す
status: Done
assignee: []
created_date: '2026-12-28T16:07:52Z'
updated_date: '2026-12-29T18:06:11Z'
labels: []
dependencies: []
priority: low
ordinal: 318000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-310 から分けた．Chrome の Duplicate は中身の写しを持つ別の領域を作る．Ararat の複製先は休止で始まり，複製元が一度も読み込まれていないと Chromium の kImmediate は空になるので，ディスクの上で写す道が要る（docs/reviews/2026-12-29-session-storage.ja.md，約 170 行）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 複製したタブで，元のタブの sessionStorage が読め，その後の変更は互いに影響しない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 元のタブが開いている時だけ写す形に絞り，約 100 行で実装（全部の場合を含む案は 300〜370 行だった）．直後の異常終了では空でよい．レビュー（reports/duplicate-storage-review-final.txt）の止める指摘 1 件（消した複製先に写しが残る，まれな順）を直した．Swift 全件は HDR の画面での色の 3 件のほかは合格．pstack/batch-020/work に合流．残り: エンジンの試験（SessionStorage 39，HistoryFiles 27）と実際のアプリでの確認

2026-12-30: エンジンの試験に全部合格（SessionStorage ほか 65，HistoryFiles 27）．サイトデータの消去では写しの値が消える．Chromium は「どの領域にどのサイトがあったか」の記録だけを残す（開いている普通のタブと同じ）

2026-12-30: 実際のアプリで確認した（reports/upgrade-0020-final.txt）．複製，フォルダ，終了と起動，消去，Archive，削除，元を閉じる，が合格．55 個のタブのフォルダの複製で，画面の停止は最長 29 ms

0.0.20-preview.1 で公開（2026-12-30）
<!-- SECTION:NOTES:END -->
