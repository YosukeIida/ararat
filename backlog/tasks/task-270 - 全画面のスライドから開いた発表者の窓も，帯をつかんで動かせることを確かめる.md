---
id: TASK-270
title: 全画面のスライドから開いた発表者の窓も，帯をつかんで動かせることを確かめる
status: Done
assignee: []
created_date: '2026-12-27T03:46:56Z'
updated_date: '2026-12-27T07:56:41Z'
labels: []
dependencies: []
priority: medium
ordinal: 276000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: ページから開いた窓の帯とドラッグは，通常の状態だけを試験している．スライドを全画面にして発表者の窓を開く場合（Egatari の f の後の p，2 画面での発表）は試していない．
なぜ: 全画面の窓ではドラッグを止める作りなので，発表者の窓まで全画面で開くと，帯がつかめず動かせない．
終わり: 全画面のスライドから開いても，発表者の窓に帯が出て，つかんで動かせる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ページが全画面の時に window.open(url, 'deck-presenter', 'width=1400,height=820') で開いた窓に帯が出て，つかんで動かせる
- [x] #2 緑のボタンで窓を全画面にしている時も，発表者の画面が別の窓かタブで開き，操作できる
- [ ] #3 2 画面で，スライドを片方に全画面で出し，発表者の窓をもう片方に開いて動かせる．VM で 2 画面を作れなければ，未確認と書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の調査: 通常の場合は f118f8bc（v0.0.7）で直っている．WindowDrag.allowsDrag は styleMask に .fullScreen があると false．Chromium は，窓を緑のボタンで全画面にしている時の popup をタブに変え，ページが全画面の時は非アクティブで開く（browser_web_contents_delegate.cc の AddNewContents）．全画面で開くかは推測で，再現は未確認．Egatari 側の呼び出しは kit/deck.js の openPresenter と presentOnScreens．

2026-12-27: #1 は VM で再現し（data/gate035-hand/result.md の 5），直した．#2 は今のままで合格．#3（2 画面）は VM で作れず未確認．最終候補（pstack/easy-sync-review/work）に入っている．Swift 1,629 件合格．中継の全件と VM の確認中で，合格したら 0.0.11-preview.7 と 0.0.11 に入る

2026-12-27: #1 と #2 は VM で合格し，develop に統合した．#3（2 画面）は VM で作れず未確認．実機で問題が出たら開き直す
<!-- SECTION:NOTES:END -->
