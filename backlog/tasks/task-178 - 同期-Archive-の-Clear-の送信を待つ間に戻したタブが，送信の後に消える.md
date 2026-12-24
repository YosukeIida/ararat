---
id: TASK-178
title: '同期: Archive の Clear の送信を待つ間に戻したタブが，送信の後に消える'
status: Done
assignee: []
created_date: '2026-12-24T03:48:29Z'
updated_date: '2026-12-24T08:52:53Z'
labels: []
dependencies: []
priority: high
ordinal: 184000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Clear Today か Archive Tabs Below → Clear Archive → 5 秒以内に Undo とすると，タブは Today に戻るが，送受信の後に全 Mac から消え，知らせも出ない．restore_item で戻した時も同じ．原因: v2 の Clear は送信の列に削除を足すが，後で Archive から出た項目を外さない（旧方式は store.rs の prune_clear が外していた）．FFI の順での再現は t1vc（段階 3 の写し）．develop での再現と実画面は確認中．Preview の前に直す（決定 539）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Clear の送信を待つ間に戻したタブとフォルダは，送受信と再起動の後も全 Mac に残る
- [x] #2 戻した後に再びアーカイブした項目は，前の Clear で消えない
- [x] #3 既に署名した Clear と重なって消える時は，タイトルと URL の付いた通知が出て，新しいタブで開ける
- [x] #4 戻していない項目は，今と同じに全部消える
- [x] #5 実画面で Undo の経路を確認する
- [x] #6 Space の削除 → Clear Archive → 送る前の Arc の取り込み直しで，戻った項目が全部残る
- [x] #7 Clear をせずに取り込み直した時も，項目は元の場所に残る（別の commit．問題が出たら外して既知の問題にする）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop の db7b5aa4 でも再現（Clear Today の 3 件，Archive Tabs Below の 1 件．どちらも両方の Mac の DB から消える）．random_edits は全部の Mac の一致だけを見ていたため，この消失を見つけられなかった．項目ごとに消えてよい理由を記録し，理由の無い消失を失敗とする検査を足す（544）．

2026-12-24: develop 47399bee に統合．試験は clear_pending_*，space_reimport_*，notices_during_first_install．残りは 5（実画面の Undo）．

2026-12-24: 実画面で確認した（macOS 27 の VM，gate025 のアプリ 2 つと手元の中継）．中継を切って Clear → Clear Archive → 2.6 秒後に通知の Undo．つなぎ直した後も戻した 2 つは両方に残り，戻していない 3 つは両方から消えた．
<!-- SECTION:NOTES:END -->
