---
id: TASK-109
title: '同期の作り直しの単位 6: merge の State を作り直す'
status: Review
assignee: []
created_date: '2026-12-21T08:02:43Z'
updated_date: '2026-12-21T08:23:39Z'
labels: []
dependencies:
  - TASK-106
ordinal: 115000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 6．merge.rs の State.batches，heads，checkpoint の欄と at(heads()) による再生を，Key ごとの Entry の frontier を永続化した表に替える（§5）．frontier を selected，winner，fields::rows に渡し，導いた workspace を修復する．§5 の merge と修復の場面を両方の配送順で確かめる．単位 5（統合済み）の上に乗る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 merge.rs の State が Key ごとの frontier の表になり，batch の履歴と再生の経路が無い
- [ ] #2 §5 の merge の規則（明示の削除が勝つ，復元はすべての削除を観測する，生成と存在を先に決める，(millis, counter, device, sequence) の比較，last_selected の最大，未知の版の保持）を両方の配送順で試験している
- [ ] #3 §5 の修復（item_place，フォルダの循環，Today と Archive への退避，同じ fractional key，Clear Archive の再開）を両方の配送順で試験している
- [ ] #4 Dot と依存（epoch，incarnation，連番）と observed_by の ≥ の比較を試験している
- [ ] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vc の実装ができた（syncmerge-1.md）．State を Key ごとの永続化した frontier に替え，旧ログの署名時点の検証は LogState に分けた．Rust 1,158 件と 4,000 タブの試験が成功．t1vd の審査中．
<!-- SECTION:NOTES:END -->
