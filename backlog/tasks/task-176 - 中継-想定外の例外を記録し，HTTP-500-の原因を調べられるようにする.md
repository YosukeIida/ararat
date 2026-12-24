---
id: TASK-176
title: '中継: 想定外の例外を記録し，HTTP 500 の原因を調べられるようにする'
status: To Do
assignee: []
created_date: '2026-12-24T03:01:57Z'
labels: []
dependencies: []
priority: medium
ordinal: 182000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
server/src/wire.ts の failure() は，HttpError 以外の例外を 500 にして返すだけで，例外の種類も文も残さない．2026-12-24，配備から 11 秒後の計測用の Worker で最初の POST /v1/groups が 500 になった（cf-ray a6ec581c9cb77341-NRT，DO 側の記録なし）．38 秒後の再実行では起きなかった．新しい Worker の反映待ちと推定するが，記録が無く断定できない．以前の slot の 500（788 秒）も同じ理由で原因が分からない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 HttpError でない例外の名前と文を，要求の種類と一緒にログへ残す．本文，鍵，グループ ID，端末 ID は残さない
- [ ] #2 本番でもこのログを読める設定にするかを決め，理由を docs に書く
<!-- AC:END -->
