---
id: TASK-176
title: '中継: 想定外の例外を記録し，HTTP 500 の原因を調べられるようにする'
status: Done
assignee: []
created_date: '2026-12-24T03:01:57Z'
updated_date: '2026-12-25T10:20:25Z'
labels:
  - unit:relay-error-analytics-fix
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/relay-error-analytics.md
priority: medium
ordinal: 182000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
server/src/wire.ts の failure() は，HttpError 以外の例外を 500 にして返すだけで，例外の種類も文も残さない．2026-12-24，配備から 11 秒後の計測用の Worker で最初の POST /v1/groups が 500 になった（cf-ray a6ec581c9cb77341-NRT，DO 側の記録なし）．38 秒後の再実行では起きなかった．新しい Worker の反映待ちと推定するが，記録が無く断定できない．以前の slot の 500（788 秒）も同じ理由で原因が分からない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 HttpError でない例外の名前と文を，要求の種類と一緒にログへ残す．本文，鍵，グループ ID，端末 ID は残さない
- [x] #2 本番でもこのログを読める設定にするかを決め，理由を docs に書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装の子（Codex）に渡した．基点は 172 を含む refs/orch/m104

実装済み（fdeb805d．発生場所の記録を追加）．本番の Workers Logs を有効にする設定を含む．配備は owner の承認の後

fdeb805d で server の試験が全部合格（Node 11，Vitest 143，Rust の --checkpoint）．--cycle は同期の組の全試験で流す

親が差分を読み，問題なし．レビューの子は使わない．残りは同期の組の後の統合と，owner の承認の後の配備

2026-12-25: 親の確認に加えて，Claude Opus の子がレビュー中

2026-12-25: Claude Opus のレビューで，統合を止める指摘（reports/review-176.txt）．親の「問題なし」は取り消す．
- 独自の記録に，Cloudflare が要求の URL を自動で付ける．URL の path にグループ ID が入るため，「グループ ID は残さない」に反する．自動の伏せ字は，同じ形の値の約 14% で外れる（計算値）．
- 根拠は公開資料と第三者の実測．このアカウントの実物では未確認．計測用の Worker で確かめる（配備は owner の承認が要る）．
- 直しの候補: Tail Worker で本文だけを残す（レビューの推奨）か，path の残留を受け入れて文書を直す．owner が決める．
- ほかに，DO のリセット，過負荷，接続断を区別できないこと，HttpError(500) が記録されないことも直す．
- 次の Preview の中継の更新には含めない．

2026-12-25 owner の決定: 記録先を console.error（Workers Logs）から Workers Analytics Engine の writeDataPoint() に替える．本番の Workers Logs は無効に戻す．
- 理由: 本番は Workers Free で，Tail Worker は有料プラン専用なので使えない．URL の path の残留を受け入れる案は，グループ ID を残さない条件を満たさないので採らない．Analytics Engine は Free で 1 日 10 万件まで書け，保存は 3 か月．docs に URL が自動で付く記載は無い．設定は @cloudflare/config の bindings.analyticsEngineDataset() にある（型定義で確認）．
- 渡す値は，今の console.error と同じ許可リスト方式の項目だけにする．index にも利用者の値を入れない．書き込みの失敗で応答を変えない．
- レビューの指摘 2 も一緒に直す: retryable，overloaded，durableObjectReset を真偽値で記録し，DO のリセット・過負荷・接続断を見分ける．指摘 3 の HttpError(500) も記録する．
- docs（sync-operator の英語版と日本語版）に，保存先，保存期間，SQL API での読み方，必要な token の権限（Account Analytics Read），強制終了では記録が残らないことを書く．
- 未確認: 保存された行に，渡した値と時刻以外の利用者を特定できる項目が付かないこと．計測用の Worker で実物の行を見て確かめる．計測用と本番の配備は，どちらも準備ができた時点で owner の承認を取る．
次: 親が上の内容で直しの子を出す．owner の回答待ちは解消した

2026-12-25: Analytics Engine に替える実装を子（Codex）に渡した．配備はしない

2026-12-25: Analytics Engine に替えた（d81ff5b3）．子（Claude）がレビューと軽い試験をしている．配備はまだ

2026-12-25: Claude Opus のレビューで，利用者の値が入る道は無く，統合を止める指摘も無し（reports/review-176b.txt）．tsc，Node 10 件，Vitest 144 件が合格．直す点が 3 つ: 未認証の送信元が記録を増やせる，Analytics Engine の有効化の手順が無い，発生位置の読み方．枠が空いたら子（Codex）に渡す（envelopes/pstack/relay-error-analytics-fix.md）

2026-12-25: 仕上げを子（Codex）に渡した

2026-12-25: レビューの 4 点を直した（755239fd）．検証の子が軽い試験を流している．残りは中継の試験（乱数の後）と，計測用の配備（owner の承認）

2026-12-25: 仕上げの版（755239fd）で，tsc，Node 10 件，Vitest 145 件が合格．中継の試験は乱数 500 種の後．

owner に聞いていること: 計測用の Worker（ararat-sync-measure）を配備し，エラーを 1 件起こして，保存された行に URL，IP，グループ ID が付かないかを見て，Worker を消してよいか．本番には触らない

2026-12-25 owner の承認: 計測用の Worker（ararat-sync-measure）の配備，エラー 1 件，保存された行の確認，Worker の削除．本番は含まない

2026-12-25: 計測用の Worker で実物の行を確かめた（data/measure-176/rows.json）．行は 1 件で，入っているのは，メソッド，経路の型，例外の型，診断，3 つの真偽値，発生位置，dataset，時刻，サンプリングの間隔だけ．URL，グループ ID，エポック番号，IP，端末，本文，鍵は，どの列にも無い．Worker は削除し，設定も戻した．試験の行は約 3 か月残る．
残り: 中継の試験（乱数の後），次の Preview の後の統合，本番の配備（owner の承認が別に要る）．実際の Durable Object のリセットなどでの値は未確認

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．本番の中継への配備は，次の中継の更新で行う（owner の承認が要る）．
<!-- SECTION:NOTES:END -->
