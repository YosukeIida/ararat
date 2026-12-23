---
id: TASK-143
title: 回収の位置が手元の連鎖の始点より前にあるときも，境界の署名を検査する
status: To Do
assignee: []
created_date: '2026-12-23T04:40:00Z'
labels: []
dependencies:
  - TASK-118
priority: medium
ordinal: 149000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件（決定 280）．TASK-118 の条件 10 から移した．

通常の同期（ack.rs の collect）は，回収の位置が手元の連鎖の始点より前にあると，境界の manifest の revision，グループ，世代だけを見て位置を進める．署名が不正でも，署名者が名簿に無くても通る．再設定と復旧の読み取りには検査がある．決定 151 で見送り，項目 08 で足すとしていたが，抜けていた．設計書 §4 の「署名は検査しない」は今の実装のとおり．

151 の整理では，信じる範囲は参加時の回収の位置から連鎖の始点までで，失うのはその範囲の削除の証拠を早く捨てること．**偽の境界で，消したタブが戻るか，Mac の間で内容が一致しなくなるかを先に確かめる．** 一致しなくなるか編集が失われるなら，Preview の条件に上げる．

根拠: reports/syncrecover-review-52.md，design-to-orch-joinfloor-151.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 始点より前の境界でも，その時点の名簿で署名を検査し，不正な署名と，名簿に無い署名者を拒否する
- [ ] #2 参加した直後，再設定の後，交代をまたいだ正しい Mac が，この検査で止まらない
- [ ] #3 設計書 §4 を日英とも直している
<!-- AC:END -->
