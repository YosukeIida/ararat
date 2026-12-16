---
id: TASK-049
title: 初回同期の後に追加したプロファイルが，ほかの Mac にも現れるようにする
status: To Do
assignee: []
created_date: '2026-12-16T16:31:40Z'
updated_date: '2026-12-16T16:39:18Z'
labels: []
dependencies:
  - TASK-045
type: bug
ordinal: 55000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
design が VM で見つけた（syncfirst-design-3.md，039 + 044 + 040 の統合版 e0de9465，macOS 27.2.1，手元の中継）．A と B を同期した後，A で 2 つ目のプロファイルを含む Arc のデータを取り込むと，Default の space は B に届くが，新しいプロファイルとその space は届かない．約 4 分待っても現れず，B は「Independently verified」，送信待ち 0 件と表示する．足りないことも，加える方法も，オーナーに示されない．原因の見込み（コードを読んだだけ）: 共有プロファイルにこの Mac のディレクトリを割り当てる処理が，初回同期の経路（initial_publish.rs）にしかない．再起動で直るか，914b528e でも起きるかは未確認．同期を案内する Stable の条件とする．分析を先に行い，実装は TASK-045 のディレクトリを用意する処理の後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 修正前に失敗する core の試験で原因が確かめられ，そのプロファイルを参照するタブ，規則，移動がどうなるかが示されている
- [ ] #2 同期中に届いた新しいプロファイルに，空のディレクトリが自動で用意され，その space とタブが表示される．サインインは Mac ごとのままである
- [ ] #3 ディレクトリを作れないときと，途中で再起動したときの動作が決まり，試験がある
- [ ] #4 割り当てる前に削除されたプロファイルには，何も作られない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
VM では，B に一度も表示されなかったプロファイルを A で消すと，そのタブは B のアーカイブに出て復元できた（sync-merged-design-1.md）．B の再起動で現れるかは design が確かめている．
<!-- SECTION:NOTES:END -->
