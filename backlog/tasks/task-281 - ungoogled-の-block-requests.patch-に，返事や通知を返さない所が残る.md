---
id: TASK-281
title: ungoogled の block-requests.patch に，返事や通知を返さない所が残る
status: In Progress
assignee: []
created_date: '2026-12-27T12:22:12Z'
updated_date: '2026-12-27T12:33:57Z'
labels: []
dependencies: []
priority: low
ordinal: 287000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-280 の調査（docs/reviews/2026-12-27-close-twice-ntp.ja.md）で見つかった．認証情報の関連付け，背景の一覧，スペルチェックの辞書の取得で，呼び出し元に返事が無い．利用者の画面で待ち続ける所があるかは未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 それぞれ，利用者から見える影響が分かり，影響がある所は失敗の返事を返す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（blocked-callbacks）に出した．0.0.13 向け

2026-12-27: 直しが届いた（ba5cc950）．返事が要るのは 2 か所（API キーがある時の認証情報の関連付け，背景の一覧）で，普段の画面には出ない．ほかの 6 か所は変更不要（docs/reviews/2026-12-27-blocked-callbacks.ja.md）．親が差分を読んだ．0.0.13 の束（pstack/blocked-callbacks/work）に 054，278〜280 と一緒に入れた．残り: エンジンの build，components_unittests の 2 件，VM
<!-- SECTION:NOTES:END -->
