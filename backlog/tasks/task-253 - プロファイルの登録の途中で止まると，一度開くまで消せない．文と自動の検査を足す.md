---
id: TASK-253
title: プロファイルの登録の途中で止まると，一度開くまで消せない．文と自動の検査を足す
status: Done
assignee: []
created_date: '2026-12-26T07:22:16Z'
updated_date: '2026-12-26T22:49:26Z'
labels: []
dependencies: []
priority: low
ordinal: 259000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-248 のレビュー（reports/delete-unopened-review-2-final.txt の (b)）で見つかった．データは消えず，同期も止まらない．1. 登録の途中（最大 10 秒）で強制終了すると，ファイルはあるが登録が無い状態になり，Delete Profile が断られる．「New Space…」でそのプロファイルに Space を作って開けば消せる見込み．2. 履歴の印を書いている瞬間は一度だけ断られることがある．3. 自動の VM の検査（ProfileDeleteCheck）に，ディレクトリはあるが登録が無い Sync-… の場合が無い
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 断る時の文が，一度開いてから消すことを案内する
- [x] #2 ProfileDeleteCheck が，登録の無い Sync-… のプロファイルを消す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 似た残り（reports/fallback-review-2-final.txt の B1）: 代わりの名前の検証に失敗した後は，Retry しか選べず，Cancel Deletion が使えない．起動はできる．検証に失敗した候補を除いて次を選ぶ処理と，取り消せる条件を足す

2026-12-27: README だけが残った時に登録し直す案（Codex，data/task253-readme-only.patch）は入れない．Chromium は README の直後に設定や Cookie のファイルも作るので，強制終了の多くでは効かない見込み．先に，次の候補の VM で，登録の途中に強制終了した時に残るファイルと，New Space… で開いてから消せるかを見る．それから，確かめ方（DB の結び付きと Sync-UUID の名前で足りるか）を決める

2026-12-27: VM で，残るファイルは README だけとは限らず（3〜51 個），New Space… で開けば消せた．中のファイルで断るのをやめ，登録してから消す形に直した（unopened-profile-delete．レビュー OK）．Arc の取り込みの Profile N も同じ．次の VM で見る

2026-12-27: VM で，登録の途中の強制終了 4 回と，Arc から取り込んだ物が，断られずに消えた．develop に統合した
<!-- SECTION:NOTES:END -->
