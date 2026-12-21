---
id: TASK-104
title: 閉じたタブの Archive を 365 日で全 Mac から消す
status: To Do
assignee: []
created_date: '2026-12-21T05:36:13Z'
updated_date: '2026-12-21T11:22:01Z'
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
- [x] #1 設計書に保存期間の節（対象，期限の起点，削除の手順と 1 日の上限，表示）が日英で入っている
- [ ] #2 これから Archive に入るタブだけが 365 日で全 Mac から消え，今ある Archive と期限前の Archive は消えないことを試験で確かめている
- [ ] #3 Settings に期間が示され，消す前に design の文言で知らせる
- [ ] #4 削除が回収の規則（同意済みの範囲，1 日の上限）に従い，日をまたいで再開できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: design の判断で単位 9（回収）の後の単位 9a に入れる．Settings の期間と消す前の知らせも 9a に含め，単位 13 に分けない（消す仕組みだけが知らせ無しで develop にある状態を作らないため）．文言は 9a の指示書を書く前に design に聞く．設計書の保存期間の節は 9a の前に小さい commit で足す．

2026-12-21 design の文言（画面は英語）: Settings › Sync の行は見出し “Archived tabs”，値 “Kept for 1 year”，補足 “Tabs you archive from now on are removed from all your Macs after 1 year. Tabs already in Archive are kept.”．消す 7 日前から Archive の一覧の上に帯 “n tabs will be removed from Archive within 7 days. Restore a tab to keep it.”（n = 1 は “1 tab will be removed …”）．消した後は次に Archive を開いたとき 1 回 “n tabs archived more than a year ago were removed.”．同期を使っていない Mac では期限で消さないので，行も帯も出さない．

2026-12-21: design: 設計書の節（AC #1）は単位 6 の統合後に空いた席で書く（単位 7 と並べてよい）．

2026-12-21: 設計書の節（AC #1）を t1vf が書いている（worktree archiveretention，branch docs/archive-retention）．

2026-12-21: 設計書の節（§5，§7 単位 9a，日英）を origin/docs/archive-retention 043a4703（develop 73597a91 の上）に push．design の判断: 対象は適用後に明示的に Archive に入れたものだけ（起点は中継の UTC），予告は全 Mac が共通の期限から 7 日前に出す，DO が自分の時計で期限を確かめて削除を受ける，上限 1,024 件/UTC 日（回収込み 4,176 行），単位 8・9 の後．

実装時の注意: 節は期限切れの件数を day_budget に数えると書くが，day_budget は v1 と共有の schema で charge() が位置で INSERT する（syncack-review-1.md M-1）．列を足すと旧経路と既存の DO に及ぶので，単位 9 の中継側と同じく meta の空き行を使うかを実装の単位で決める．

2026-12-21: 設計書の節を develop に統合（52fc11dd）．実装（AC #2〜#4）は単位 8・9 の後．
<!-- SECTION:NOTES:END -->
