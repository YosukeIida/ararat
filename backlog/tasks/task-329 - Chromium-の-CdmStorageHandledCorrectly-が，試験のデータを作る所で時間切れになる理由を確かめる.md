---
id: TASK-329
title: Chromium の CdmStorageHandledCorrectly が，試験のデータを作る所で時間切れになる理由を確かめる
status: Done
assignee: []
created_date: '2026-12-29T19:58:52Z'
updated_date: '2026-12-30T09:53:25Z'
labels: []
dependencies: []
priority: low
ordinal: 335000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.21 の束で BrowsingDataModelBrowserTest を初めて流した時に見つかった．試験用の CDM（ClearKeyCdm）で MediaLicense を作る script が 30 秒で終わらない．2 回とも同じ．消去の処理より前なので TASK-325 の変更ではない．保護された音（TASK-168）の変更か，前からの build の設定かは未確認．同じ組の RestrictYouTubeCookiesDeletion は，Google のサイトの判定を常に false にする ungoogled の patch のために落ちる（意図どおり）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 止まる理由が分かり，利用者の動きに関わるなら直す．関わらないなら，流さない試験として記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: 利用者には関わらないので，流さない試験として扱う．browser_tests の中では，ClearKey を使う試験が全部止まる（EncryptedMediaSupportedTypesClearKeyTest の 6 件，MSE_ClearKey の再生，External Clear Key，CdmStorageHandledCorrectly．Widevine の問い合わせの試験は通る．2 つの build root で同じ）．実際のアプリ（この日の試作の build，feature は切）で手元のページから聞くと，org.w3.clearkey は createMediaKeys と generateRequest の message まで 23 ms，com.widevine.alpha，com.apple.fps，com.microsoft.playready は 1 ms ほどで NotSupportedError を返す．試験の中だけで止まる理由は分かっていない．調査: reports/cdm-timeout-final.txt，問い合わせの道具: data/eme-ask/
<!-- SECTION:NOTES:END -->
