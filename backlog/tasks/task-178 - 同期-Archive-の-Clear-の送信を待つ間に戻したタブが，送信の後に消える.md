---
id: TASK-178
title: '同期: Archive の Clear の送信を待つ間に戻したタブが，送信の後に消える'
status: To Do
assignee: []
created_date: '2026-12-24T03:48:29Z'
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
- [ ] #1 Clear の送信を待つ間に戻したタブとフォルダは，送受信と再起動の後も全 Mac に残る
- [ ] #2 戻した後に再びアーカイブした項目は，前の Clear で消えない
- [ ] #3 既に署名した Clear と重なって消える時は，タイトルと URL の付いた通知が出て，新しいタブで開ける
- [ ] #4 戻していない項目は，今と同じに全部消える
- [ ] #5 実画面で Undo の経路を確認する
<!-- AC:END -->
