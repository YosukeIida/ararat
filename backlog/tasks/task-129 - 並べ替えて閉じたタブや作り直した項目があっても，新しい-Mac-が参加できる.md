---
id: TASK-129
title: 並べ替えて閉じたタブや作り直した項目があっても，新しい Mac が参加できる
status: Done
assignee: []
created_date: '2026-12-22T14:19:56Z'
updated_date: '2026-12-22T16:57:12Z'
labels: []
dependencies: []
priority: high
ordinal: 135000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-118 の項目 07 の審査（reports/syncrecover-review-10.md）で見つかった，前からある不具合．0.0.9 には無い．タブを並べ替えて同期し，その後に閉じて同期すると，新しい Mac の参加が Unverified membership clock で必ず失敗し，失敗した Mac が端末の枠を使う．承認の後に，削除済みの項目を同じ ID で作り直すと，参加が Invalid pinned deletion evidence で失敗し続ける．再設定の処理（reset.rs の install_current）も同じ照合を使うので，同じことが起きるかを確かめる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 タブを並べ替えて同期し，閉じて同期した後に，新しい Mac が参加でき，内容が一致する
- [x] #2 同じ操作の間に離れていた Mac が，再設定で同期を再開できる
- [x] #3 承認の後，参加が終わる前に，削除済みの項目が同じ ID で作り直されても，参加できる
- [x] #4 ランダムな編集の試験の最後に，新しい Mac の参加と再設定を行い，全部の Mac の内容が一致することを確認する
- [x] #5 タブの入った Space やフォルダを消し，その削除の行が回収された後でも，新しい Mac の参加と再設定ができ，消した場所にあったタブが全部の Mac で同じ場所に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 最初の 2 件の直しは審査中（refs/orch/syncjoin-1）．調べる中で 3 件目（Space の削除と回収の後の参加）を再現した．

2026-12-23: 10b1e259 で develop に統合．直した場合は 4 つ（閉じたタブとの順序，招待と参加の間の回収，消した Space のタブ，消したプロファイルを指す規則と Space）．Rust 1,425，中継 310，新しい 500 seed がすべて成功．消したプロファイルで作った Space と規則の保留は TASK-131．
<!-- SECTION:NOTES:END -->
