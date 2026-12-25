---
id: TASK-131
title: 消したプロファイルで作った Space と規則が，保留のまま残り続けないようにする
status: Done
assignee: []
created_date: '2026-12-22T15:10:27Z'
updated_date: '2026-12-25T10:20:24Z'
labels:
  - unit:removed-space-notice
dependencies:
  - TASK-118
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/removed-space-notice.md
priority: medium
ordinal: 137000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの削除が先に中継へ届き，それを知らない Mac がそのプロファイルで Space か規則を作ると，その 1 件は検査で送れず，保留され続ける．ほかの編集は送られる．保留の Space か規則を消すと，保留も消える．TASK-129 の審査で見つかった．129 の変更の前からある動作（syncrecover-review-11.md の「前からある動作」）．乱数の試験では，検査による保留は失敗と数える決まりなので，起きる組み合わせが試験に入ると失敗する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この場合に利用者に何が見えるかを確認し，記録している
- [x] #2 作った Space と中のタブを失わずに，保留が利用者の操作なしで終わるか，何をすればよいかが画面で分かる
- [x] #3 乱数の試験が，プロファイルの削除と，そのプロファイルでの Space と規則の追加を同時に行う
- [x] #4 同期済みの Space のプロファイルが消された場合と同じ結果になる: Space と規則を取り除き，中のタブは 1 件も失わずに Archive に残る．途中で切断や終了があっても，最後に同じ結果になる
- [x] #5 取り除いたことを，今ある案内と同じ場所に Space の名前を入れて知らせ，再起動しても残る
- [x] #6 保留が既にある DB を新しい版で開いた場合も，同じ形で終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: 利用者に見えることを確認した（syncbusy-review-2-14.md．TASK-129 の途中の版 syncjoin-1c）．保留は Space の 1 件だけで増えず，中のタブは届くが，どの Mac でも Archive に出る．受信，ACK，回収，ほかの編集は進む．保留の Space は使えず，開いたタブはすぐ Archive に移る．Space を消すと直る．設定の文には，原因の Space の名前と直し方が出ない．同期を再設定すると Space は消える．直す案（未検証）: プロファイルの削除を受け取ったときに，そのプロファイルを使う未送信の Space と規則も消し，案内を出す．

2026-12-23: design の決定（design-to-orch-held-218.md）．Stable の条件とし，Preview の既知の問題に載せる．着手は単位 12 の後．別のプロファイルには付け替えない（Cookie とログインを分ける境界なので，利用者が選んでいないプロファイルでページを開くことになるため）．今の同期済みの Space の扱いがこの形と違うなら，着手の前に design に知らせる．案内の文は実装のときに design が決める．

2026-12-24: 未送信の Space と規則を外す直し（retiredjoin-5，TASK-163 と同じ束）の審査 83 で，#2 と #6 が満たされた（develop への統合の後に印を付ける）．#4 は，規則が手元に残ってその Mac が参加し直せない件だけが残り，Preview で直す（design-to-orch-478.md）．「同じトランザクションで」は外した．目的は途中で終わっても同じ結果になることで，切断と再起動の試験で確かめたため．#3 は別の乱数の試験として先に行う．#5 は Stable に残す．

2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の syncrecover-review-80，83，87，retiredrandom-1（#3），syncbusy-review-2-86 の B．残りは #5（知らせ）だけ．

2026-12-25: 今は子に渡していないので To Do に戻した．残りは受け入れ条件のとおり

2026-12-25: 残りの #5 を子（Codex）に渡した．基点は同期の組（8e872fb8）

2026-12-25: 実装が完了（0356922f）．親が差分を読み，問題なし．検証の子が Swift の試験を流している．残りは，中継の試験（乱数の後），日本語の設計書への追記，TASK-174 と合わせた時の表示の確認

2026-12-25: 検証の子が Swift 173 件を流して合格．日本語の設計書を足した．残りは，中継の試験（乱数の後）と，TASK-174 と合わせた時の表示の確認

2026-12-25: 10 件をまとめた版（pstack/after-sync/work，9e16c7e5）で，中継の試験 967 件，Rust 1466 件，乱数 40 種が合格．不合格は 200 の試験の前提の誤り 1 件だけで，直して合格した．Swift の全試験は流し直し中．残りは，次の Preview の後の統合

2026-12-25: Swift の全試験 1520 件も合格（--no-parallel）

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
