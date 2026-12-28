---
id: TASK-287
title: この Mac だけに残る物が画面で分かり，共有に戻せるようにする
status: Done
assignee: []
created_date: '2026-12-27T14:30:38Z'
updated_date: '2026-12-28T07:51:24Z'
labels: []
dependencies:
  - TASK-289
priority: medium
ordinal: 293000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-048 のレビューで見つかった．この Mac だけのフォルダに一度入れたタブは，共有の Space に戻しても送られず，画面にも出ない．入口は大きすぎる単独のタブと，削除されたプロファイルを保つ時の大きすぎるフォルダ．TASK-048 の #1〜#3 と合わせて考える
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この Mac だけの物が画面で分かる
- [x] #2 共有に戻す操作がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: 全ペインがこの Mac だけの分割に共有のタブを入れると，出した後も同期が戻らない（再現済み）．除外の理由を記録が区別しないため，保存の形から考え直す必要がある．この task で扱う

2026-12-28: owner の承認で Medium に上げた．2 台で同期を始める前後に当たりうる，「この Mac だけ」の扱いの問題

2026-12-28: 保留: TASK-289 と同じ除外の記録を書き換えるので，289 の後

2026-12-28: TASK-289 のレビューから足す範囲: 非共有に倒した後，1 つずつでなくまとめて共有に戻す操作．新しいグループの作り直しの時に，この Mac だけの物を確認する画面

2026-12-28: Codex（local-only-screen，medium）に出した．保存の形を変える必要がある時は，止まって報告させる

2026-12-28: 設計（docs/reviews/2026-12-28-local-only-screen.ja.md）は SCHEMA を 13 に上げて理由を保存する案で止まった．親の決定: 保存の形は変えない．一覧で見えて利用者が戻せれば，分割から出した後に同期が戻らない件も解ける．理由の区別と自動の再開は作らない．実装は local-only-list（Codex medium）．送る物が変わるので，届いたらレビューを通す

2026-12-28: 実装が届いた（3cb1df2a2．core 1,378，ffi 217 合格）．Claude（local-only-list-review，medium）がレビュー中．Swift は親が流す

2026-12-28: レビューで止める 1 件（ほかの Mac での削除を受け取る前に共有に戻すと，両方の Mac から黙って消える）．選んでいない物が送られる道は無し．Swift は全件の中身が合格したが，足した試験が窓を残して失敗扱い．local-only-list-2（Codex medium）が直している

2026-12-28: 止める 1 件と 5 件，プロファイルが消えた Space，設定とルールの除外を直した（7e3632b21．core 1,387，ffi 217 合格）．直した所の確認中（local-only-check，medium）．Swift は親が流す

2026-12-28: 確認で止める 1 件（送れない編集があると，組み直しで戻す操作が弱まり，タブが両方から消える．送信も 2 秒→122 秒に延びる）．include-rebase（Codex medium）が直している

2026-12-28: 組み直しでも戻す操作を保つ直し（8d5a71d58．core 1,392，ffi 217 合格．40 件の送信は 2 秒に戻った）を 0.0.14 の束に合流．短い確認中（include-rebase-check，medium）

2026-12-28: 最後の確認に合格（reports/include-rebase-check-final.txt．504 通りで，止まり，不一致，意図しない消失は 0）．残り: 0.0.14 の全 VM

2026-12-28: 0.0.14 を Stable に公開した（7a9f4e628）．Rust 1,612，Swift 1,668，中継 1,178，全 VM（27 と 26.4 が各 194．gate061）に合格
<!-- SECTION:NOTES:END -->
