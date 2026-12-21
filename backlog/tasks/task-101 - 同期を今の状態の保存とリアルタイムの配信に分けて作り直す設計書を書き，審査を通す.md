---
id: TASK-101
title: 同期を今の状態の保存とリアルタイムの配信に分けて作り直す設計書を書き，審査を通す
status: Done
assignee: []
created_date: '2026-12-21T02:24:55Z'
updated_date: '2026-12-21T03:53:31Z'
labels: []
dependencies: []
ordinal: 107000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
オーナーの承認（2026-12-21）により，同期を「今の状態の保存」と「リアルタイムの配信」に分けて作り直す．まず設計書を docs/ に英語版と .ja.md 版で書き，審査を通す．入力は Codex の審査 syncredesign-review-codex-1.md，docs/sync-protocol.md，docs/architecture.md §8．本番のリレーのグループは 0 なので，後方互換と移行の層は作らない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Codex の審査の 3 つの修正（複数項目を 1 つの DO トランザクションで確定し，DO が振る revision を cursor にする．署名付き manifest を検証の手順として設計し，全体の root で CAS しない．鍵の交代は epoch ごとの暗号化した初期状態のチャンクと変更された項目の表で行い，最大の項目数で予約 1.6 万行の枠に収まることを計算で示す）が設計書に入っている
- [x] #2 オーナーの方針（過去の任意の時点への復旧は手放す．長く使わなかった Mac は 30 日の期限で tombstone と短い変更の証明を回収し，戻ったら有効な Mac の署名が付いた最新の状態に合わせて画面で知らせる．検証の強さは Keychain の pin から新しい状態へのつながりを Mac が確かめられること）が設計書に入り，戻った Mac が古い状態を土台に書いたときにもう 1 台が分岐を見つけられるかが確かめてある
- [x] #3 今の core の統合と修復の規則をそのまま使う形，(revision, id) の cursor でのページングと検証後の位置の保存，WebSocket を通知に限ること，Free の枠の計算（アーカイブで項目が増える場合を含む），リレーに見えるメタデータへの対策，消すもの・残すもの・新しく書くものと実装の順序が設計書にある
- [x] #4 TASK-077 の負荷の記録から 1 回の変更に含まれる項目の数の分布を出し，候補の表と SQL を手元の workerd で動かして課金される行数と実際の容量を確かめてある
- [x] #5 review の席の審査を通り，design に報告してある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: 設計書を develop に統合（3819de2d）．t1t3 の審査 3 回で通過．S-6（30 日不在でも pin から先の証明が残っていれば再設定しない）の反映を残す．

2026-12-21: S-6 を develop に統合（22e2b600）．設計書の採用が済んだ．
<!-- SECTION:NOTES:END -->
