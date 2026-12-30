---
id: TASK-303
title: README を，画面の画像と機能の紹介から始まる，使う人向けの内容に書き直す
status: Done
assignee: []
created_date: '2026-12-28T10:34:54Z'
updated_date: '2026-12-30T16:45:58Z'
labels:
  - docs
dependencies: []
references:
  - README.md
  - README.ja.md
  - https://byearc.com/
priority: medium
type: docs
ordinal: 309000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の依頼（2026-12-28）: 「readme がすごい見にくい．もっと byearc に載っている様な，魅力的な readme にして欲しい」．

今の README には画面の画像もアイコンも無く，何ができるかの説明が 1 文しか無い．その一方で，開発用の harness の細かい仕様が長い段落で並ぶ．Help メニューもこの README を開くので，使う人が最初に見る所に開発者向けの説明が出る．

byearc.com に載る 8 個の README を比べた（2026-12-28）．Cra，Ardia，Vane，Bay，Compass は，中央寄せのアイコンと名前で始まる．Cra と Ardia は，続けて一言の説明，ダウンロードなどのリンク，大きな画像を置き，そのあとにインストールを書く．Cra は Arc の機能との対応表も持つ．手本にするのは，短い Ardia（69 行，画像 5 か所）と，Arc からの移行の説明が厚い Cra（213 行）．文章，画像，ロゴは写さない．

構成の案（上から順）:

1. アイコン（`macos/Resources/AppIcon.svg`），名前，一言の説明，リンク（Download，Release notes，日本語），バッジは最新の版，macOS 15+，GPL-3.0 の 3 つまで
2. ウィンドウ全体の画像を 1 枚
3. 2〜3 文の紹介．Arc の操作感，Chromium と Chrome の拡張機能，アカウントの要らない暗号化した同期
4. Install．Homebrew の Stable を 1 行で先に出し，ZIP と Preview はその下に短く書く．ad-hoc 署名の古い版の `xattr` の説明は，要る版がまだ配られているかを確かめて，消すか折りたたむ
5. 機能の紹介．画像 2〜4 枚と短い文（Space，分割表示，Little Window，コマンドバーなど）
6. Coming from Arc．Arc の機能と Ararat の対応表と，取り込める物（サイドバー，履歴，パスワード，favicon）
7. Privacy and limits．危険なサイトとダウンロードを警告しないこと（docs/architecture.md の決定で README に書くと決めている）と，広告ブロックを内蔵しないこと
8. 開発者向けは 3 行ほどとリンクだけ．harness と試験の説明は `docs/development.md` に移す
9. 名前の由来とライセンス

書き出しの下書き（英語）:

> **Ararat**
> A Mac browser that keeps Arc's way of working, built on Chromium.
>
> Spaces, pinned tabs, Today tabs that archive themselves, split view and a command bar, with your Chrome extensions. Bring your Arc sidebar with you. Sync your Macs with end-to-end encryption and no account.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 README.md を GitHub で開くと，最初の画面にアイコン，一言の説明，ダウンロードのリンクがあり，続いてウィンドウの画像が見える
- [x] #2 画像は公開中の Stable を合成データで撮った物で，個人のデータと，他社のロゴや素材を写した物が無い
- [x] #3 書いた機能と Arc との対応表のすべての行を，公開中の Stable で動くと確かめた．一部だけ動く物は，そう書く
- [x] #4 危険なサイトとダウンロードを警告しないという説明が残っている
- [x] #5 開発者向けの説明は docs/development.md に移り，docs/architecture.md と docs/architecture.ja.md から README の開発の節へのリンクも直っている
- [x] #6 README.ja.md が同じ構成と内容になっている
- [x] #7 公開の前に，GitHub での表示の画像を owner に見せて了解を得る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: readme-303（Claude medium）に出した．仕上がりの画像は t27t に送り，owner の了解の後に develop へ入れる

2026-12-28: 仕上がり（branch pstack/readme-303/work，2ff2705a7）を owner に見せた．了解待ち．#3 は一部だけ: 同期の中身と Preview の並行の起動は，設計書が根拠で，公開版では直接確かめていない．push の後に，GitHub でダークの画像に切り替わるかを見る

2026-12-31: 公開した（main 1e0f79fcd）．文面は Gemini が書き直した版で，事実は t27t と親が照合．Preview との同時の起動は TASK-334 の VM で確認．同期の中身は公開版で直接は確かめておらず，全 VM の検査の同期の項目が根拠
<!-- SECTION:NOTES:END -->
