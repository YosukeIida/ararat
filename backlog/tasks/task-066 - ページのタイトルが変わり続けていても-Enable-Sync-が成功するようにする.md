---
id: TASK-066
title: ページのタイトルが変わり続けていても Enable Sync が成功するようにする
status: To Do
assignee: []
created_date: '2026-12-17T04:45:16Z'
updated_date: '2026-12-17T05:36:16Z'
labels: []
dependencies: []
priority: high
ordinal: 72000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
確認画面を見ている間にページの題名が変わると，承認が「The workspace changed」で取り消され，何度やり直しても同期を始められない．音楽の再生，チャット，未読の件数，タイマーのページで起きる．049/061 の VM の確認で見つかった（毎秒題名を変えるページで 3 回中 3 回）．core が，題名や今のページも含めた保存内容の要約の一致を求めるためである（core/ararat-core/src/sync/initial.rs の local_version）．Stable の条件（design の決定，pageleak-design-2.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 確認から承認までの間に題名，今表示しているページ，最後に使った時刻，選択，読み込みの状態が変わっても，承認が取り消されない．承認した時点の値が共有される
- [ ] #2 項目の追加，削除，移動，プロファイル，オーナーが付けた名前の変更は，今までどおり承認を取り消す
- [ ] #3 Which pages should these tabs keep? で尋ねたタブは，題名が変わっても取り消さず，URL が変わると取り消す
- [ ] #4 公開の途中や再起動の後に題名が変わり続けても，公開が終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t4 が f55abf61 の上で実装を始めた（titlechange-implementation-2-1.md）．

t1t4 が実装した（titlechange-1.md，snapshot c0296738）．試験と審査を待っている．
<!-- SECTION:NOTES:END -->
