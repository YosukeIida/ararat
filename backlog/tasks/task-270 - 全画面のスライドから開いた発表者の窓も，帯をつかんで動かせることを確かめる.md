---
id: TASK-270
title: 全画面のスライドから開いた発表者の窓も，帯をつかんで動かせることを確かめる
status: To Do
assignee: []
created_date: '2026-12-27T03:46:56Z'
updated_date: '2026-12-27T03:46:58Z'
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
- [ ] #1 ページが全画面の時に window.open(url, 'deck-presenter', 'width=1400,height=820') で開いた窓に帯が出て，つかんで動かせる
- [ ] #2 緑のボタンで窓を全画面にしている時も，発表者の画面が別の窓かタブで開き，操作できる
- [ ] #3 2 画面で，スライドを片方に全画面で出し，発表者の窓をもう片方に開いて動かせる．VM で 2 画面を作れなければ，未確認と書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の調査: 通常の場合は f118f8bc（v0.0.7）で直っている．WindowDrag.allowsDrag は styleMask に .fullScreen があると false．Chromium は，窓を緑のボタンで全画面にしている時の popup をタブに変え，ページが全画面の時は非アクティブで開く（browser_web_contents_delegate.cc の AddNewContents）．全画面で開くかは推測で，再現は未確認．Egatari 側の呼び出しは kit/deck.js の openPresenter と presentOnScreens．
<!-- SECTION:NOTES:END -->
