---
id: TASK-143
title: 中継が嘘の回収の位置を返しても，鍵の交代の後にほかの Mac が止まらないようにする
status: Done
assignee: []
created_date: '2026-12-23T04:40:00Z'
updated_date: '2026-12-26T06:42:12Z'
labels:
  - unit:floor-rotation
dependencies:
  - TASK-118
priority: medium
ordinal: 149000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件（決定 280，283）．TASK-118 の条件 10（境界の署名の検査）から移し，調べた結果で内容を替えた．

中継が実際より先の回収の位置を返し，それを信じた Mac が鍵を交代すると，ほかの Mac が「history conflicts」で止まり，正しい中継に戻しても再開しない．交代した Mac も後で「Invalid collection floor」で止まる．消したタブは戻らず，未送信の編集は端末に残る．正しい中継では起きない．

原因: 交代する Mac は，自分が聞いた回収の位置以下の削除の印を新しい基底から捨てる（rotation.rs）．受け取る Mac は，自分が聞いた位置で前後の印を比べる（transitions.rs）．

**境界の署名の検査だけでは防げない．** 本物の manifest を早すぎる境界として返しても同じことが起き，元からいる Mac でも起きる．印を基底に残すだけの案は，正しい中継の除名と再交代で失敗した．

着手の前に設計の案を design に出す: 印を捨てる条件（全部の Mac が確認した位置，交代に含める位置の署名など），保存の形と中継の変更の有無，正しい中継の除名と再交代が通ること．

根拠: reports/syncrecover-review-53.md，決定 282，283．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 中継が嘘の回収の位置を返した後に鍵を交代しても，ほかの Mac と交代した Mac が止まらず，内容が一致する．偽の署名と，本物の manifest を早すぎる境界として返す場合の両方
- [x] #2 正しい中継での除名と，続けて行う交代，参加，再設定が，今までどおり通る
- [x] #3 始点より前の境界の署名の検査が要るかを決め，設計書 §4 を日英とも今の動作に合わせている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 設計を子（Codex，floor-rotation-design）に渡した

2026-12-26: Codex の設計は途中で止められた（We take extra care with some cybersecurity requests. If you’re doing authorized security work, apply for Daybreak to get broader access.）．途中までの記録は reports/floor-rotation-design-stopped.txt，試作は data/task143-partial.diff．試作では，正しい位置，続けて行う交代，除名は通り，正しくない位置の 2 つはまだ失敗していた．**Codex には出し直さない．**続け方は owner の判断を待つ

2026-12-26: owner の返事: Claude に引き継いでよい．設計を子（Claude，floor-rotation-design-2）に渡した

2026-12-26: 設計が届いた（data/task143/design.md，reports/floor-rotation-design-final.md）．受け取る Mac が，中継から聞いた位置でなく，署名された新しい基底から，交代で使われた位置を求めて比べる．保存，送る形，中継の変更は無い．止まった Mac も更新の後に再開する．試作は指定の 5 場面と，新しい試験 25 件を通った．親の決定: 単位 1〜4 で実装する（指示書 envelopes/pstack/floor-rotation.md．書く子の枠が空いたら Claude に出す）．条件 3 は，始点より前の境界の署名の検査は要らないと決めた

2026-12-26: 実装を子（Claude，floor-rotation）が始めた

2026-12-26: 実装が届いた（floor-rotation，4 commit．reports/floor-rotation-final.txt）．中継 1,060 件が合格．乱数の種 2000007 は未送信 1 件（last_selected）で失敗し，変更前でもまれに起きる．別の Claude がレビュー中（floor-rotation-review）

2026-12-26: develop に統合した（13d8ec9b）．合わせた状態で，中継 254 件，core 1,256 件，FFI 88 件が合格．3: 始点より前の境界の署名の検査は要らないと決め，§4 を日英とも直した．残りは TASK-246，247
<!-- SECTION:NOTES:END -->
