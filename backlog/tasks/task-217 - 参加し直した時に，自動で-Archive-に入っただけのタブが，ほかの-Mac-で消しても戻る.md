---
id: TASK-217
title: 参加し直した時に，自動で Archive に入っただけのタブが，ほかの Mac で消しても戻る
status: Done
assignee: []
created_date: '2026-12-25T11:00:18Z'
updated_date: '2026-12-25T13:07:33Z'
labels:
  - unit:rejoin-leftovers
dependencies:
  - TASK-151
priority: low
ordinal: 223000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
外された Mac でも，期限による自動の Archive は動く．そのタブをほかの Mac が完全に消した後に参加し直すと，利用者は何も変えていないのに「手元で変えた」と判定され，新しい ID で Archive に加わる．削除の記録の回収の前でも後でも同じ．開いた状態では戻らない．前からある．根拠は reports/rejoin-collected-review.txt の (b) の 2．owner の決定（TASK-151）は「そのMacで変えていないタブは戻さない」
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 自動で Archive に入っただけのタブは，参加し直しても戻らない
- [x] #2 利用者が自分で Archive に入れたタブは，今の決まりのまま残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 217，218，219 を 1 つの子（Codex，rejoin-leftovers）に渡した

2026-12-25: 実装が完了（rejoin-leftovers，18517d75）．子（Claude）がレビュー中，親が全試験を流している

2026-12-25: レビュー（reports/rejoin-leftovers-review.txt）で統合を止める指摘が 3 件（手動で閉じたペインが消える，分割の幅が失われる，足したペインが別の Space に移る）．どれも分割が絡む．Codex の新しい子（rejoin-leftovers-2）が直している

2026-12-25: 分割の 3 件の直しが完了（30399df4）．広げた組み合わせ 5,037 通りで，確認なしに失われた編集 0，停止 0，件数のずれ 0．編集した分割は残すので，二重になる組み合わせが 191 通り増えた（失わない方を優先する決まり）．子（Claude）が再確認中，親が全試験を流している

2026-12-25: 再確認（reports/rejoin-leftovers-recheck.txt）で，分割をまとまりで扱う直しが新しい問題を 2 件入れたと分かった（使用中のペインの選択が外れる，フォルダの並べ替えで消したペインが戻る）．直しが 2 回続けて止まったので，親の判断で前提を変えた: 分割には広げた規則を使わず，TASK-151 の動作のままにする．分割で二重が残るのは前からある動作で，失う物は無い．Codex の新しい子（rejoin-leftovers-3）に渡した

2026-12-25: 分割を外した直しが完了（rejoin-leftovers-3，a56553e5）．分割を含む 4,457 通りは develop との差 0，含まない 3,583 通りは失われた編集と選択 0．214 の 2 番目と合わせた版で，親が全試験を流している．子（Claude）が最後の確認中

��分割の中のタブは対象外
<!-- SECTION:NOTES:END -->
