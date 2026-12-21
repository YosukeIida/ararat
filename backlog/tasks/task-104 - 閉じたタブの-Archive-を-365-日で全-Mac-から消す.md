---
id: TASK-104
title: 閉じたタブの Archive を 365 日で全 Mac から消す
status: To Do
assignee: []
created_date: '2026-12-21T05:36:13Z'
updated_date: '2026-12-21T05:38:01Z'
labels: []
dependencies:
  - TASK-101
ordinal: 110000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
オーナーの決定（2026-12-21，design-to-orch-archive-retention.md）．これから Archive に入るタブだけを 365 日残し，期限を過ぎたものは全 Mac から消す（復旧フレーズでも戻らない）．今ある Archive は消さない．無断では消さない: Settings で期間を示し，消す前に知らせる（文言は design が決める）．削除は回収の規則（同意済みの範囲，1 日の上限）に従い少しずつ行う．材料は reports/syncitems-2.md．単位 8 の計測で証明の本文が 2 KiB 近くなり，比較例で 365 日の前に通常枠を超えると分かったら，期間を短くする案を design に戻す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 設計書に保存期間の節（対象，期限の起点，削除の手順と 1 日の上限，表示）が日英で入っている
- [ ] #2 これから Archive に入るタブだけが 365 日で全 Mac から消え，今ある Archive と期限前の Archive は消えないことを試験で確かめている
- [ ] #3 Settings に期間が示され，消す前に design の文言で知らせる
- [ ] #4 削除が回収の規則（同意済みの範囲，1 日の上限）に従い，日をまたいで再開できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: design の判断で単位 9（回収）の後の単位 9a に入れる．Settings の期間と消す前の知らせも 9a に含め，単位 13 に分けない（消す仕組みだけが知らせ無しで develop にある状態を作らないため）．文言は 9a の指示書を書く前に design に聞く．設計書の保存期間の節は 9a の前に小さい commit で足す．
<!-- SECTION:NOTES:END -->
