---
id: TASK-159
title: '同期: 未送信の移動があるタブを，ほかの Mac の Clear Archive や期限の削除で黙って失わない'
status: To Do
assignee: []
created_date: '2026-12-23T17:55:09Z'
updated_date: '2026-12-23T18:03:17Z'
labels: []
dependencies: []
priority: high
ordinal: 165000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Stable の条件**（決定 356，357）．ある Mac でタブやフォルダを別の Space に移し，その移動が送れないうちに（大きすぎる，オフラインなど），ほかの Mac が元の Space を消して Clear Archive をすると，移動した側で開いているタブも全部の Mac から消え，知らせも出ない．期限の削除でも同じ．設計書の「削除が勝つ．移動だけが失われた時は知らせない」のとおりの動作だが，内容を失うので見直す．設計書の「古い put を create に変えない」「作成には新しい ID」は守る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 移動した側の内容を新しい ID で作り直して残すか，削除を勝たせて失ったタブを知らせるかを，比べた結果とともに design が決め，設計書に書いている
- [ ] #2 大きすぎて送れない場合，オフラインの場合，1 年の期限の場合で，移動した側のタブが黙って消えない
- [ ] #3 全部の Mac と後から参加した Mac の内容が一致し，内容が二重にならない
- [ ] #4 移動の無いタブは，Clear Archive と期限で今までどおり消える
- [ ] #5 共有する記録の形と中継を変えない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（決定 358，359）: 大きすぎる保留が無くても，移動した Mac がオフラインなだけで起きる（develop でも同じ）．案 X（新しい ID で作り直す）と案 Y（知らせる）は，記録の形と中継を変えずに後から入れられる見込み．X は，2 台が同じタブを移していると二重になる．本体は Stable の条件のまま．Y が決定 359 の条件を満たせば，知らせだけを Preview に入れる．

2026-12-24（調査 73 の最後）: 案 X は Clear Archive による削除を防げるが，**1 年の期限の削除は防げない**（作り直したタブが，Archive 扱いの元のフォルダに入り，また消える）．開いているページと新しい ID の対応と，分割表示の扱いも決まっていない．

2026-12-24（決定 364）: 案 Y は 1 件ずつの表示でよく，URL の文字はいつも出す．見出しは「Tab deleted on another Mac」，本文は「“{title}” was deleted on another Mac before your change was sent.」．多数の時の一覧とまとめて開く操作は無く，「Dismiss All」で残りの題名と URL も消える（制限）．

2026-12-24（決定 381）: 確認することを足す．Arc の取り込み直しで，大きすぎて送れない移動が別のプロファイルへ起きた後に，元のプロファイルを消すと，移したタブが消えるか．試験で直接作った DB では消える（reports/syncbusy-review-2-76.md の p76_profile）．

2026-12-24（決定 406）: 確認することを足す．プロファイルの食い違いが 2 段重なり，間の項目が Archive 済みで，親の Space がこの Mac に無い時，項目がどこにも表示されない．記録には残る．操作だけでは作れていない（reports/syncbusy-review-2-78.md）．届く操作が見つかれば直す．

2026-12-24（決定 423）: 直すことを足す．31 日後の作り直しの時に中継が改ざんしたページを返すと，それが手元に残り，正しい応答に戻った後も，ほかの Mac が編集するまで Invalid reset root のまま止まる．偽の内容は受け入れない（reports/syncrecover-review-79.md）．切断や同時の編集など，改ざんの無い時にも起きると分かれば，Preview の条件に変える．
<!-- SECTION:NOTES:END -->
