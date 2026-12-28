---
id: TASK-307
title: Ararat を開き直すたびに，期限の無い Cookie が消えて，サイトによってはログインし直しになる
status: Done
assignee: []
created_date: '2026-12-28T15:33:46Z'
updated_date: '2026-12-28T21:25:21Z'
labels: []
dependencies: []
priority: medium
ordinal: 313000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の調査（reports/protected-media-second-final.txt と docs/protected-media.ja.md）と，0.0.14 と 0.0.15 の更新の検査（期限の無い Cookie は，正常に終了すると消える）から．Chrome は「前回開いていたページを開く」の時に，期限の無い Cookie を残す．Ararat は起動の設定を固定していて，前のタブを復元するのに Cookie は消す．本当に利用者のログインが切れるかは，code を読んだだけで未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Restore windows and tabs の時に，期限の無い Cookie が残るべきかを，Chrome と Arc の動作と比べて決めている
- [x] #2 残すと決めたら，正常な終了の後に開き直しても，手元のサイトのログインが続く
- [x] #3 Open a new window の時と，プライベートウィンドウの動作は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: Codex（session-cookies，medium）に出した．決定: Restore windows and tabs の時は残し，Open a new window の時とプライベートは残さない（Chrome に合わせる）．消したはずの Cookie が戻る道があれば止まる

2026-12-29: 原因を確認: 起動の設定を DEFAULT に固定している（Chromium 自身の窓の復元を止めるため）ので，次の起動で消える．そのまま直すと，前の版で消えるはずだった Cookie が更新の直後にまとめて戻る．決定: 更新の後の最初の起動だけは今までどおり消し，次から設定に従う（プロファイルごとに Chromium の pref を 1 つ足す）．「今回だけ許可」などの一時的な権限は Chrome と同じにする

2026-12-29: 直しが届いた（session-cookies，8ac1fb456）．Ararat の設定を，Chromium の復元の判定に渡す形．親が差分を読み，エンジンの build と browser test 8 件を流している．レビュー中（session-cookies-review，Claude medium）．限界: 前の版に戻してから更新し直すと，前の版の Cookie が戻りうる

2026-12-29: レビューの止める指摘 1 件: Open a new window で終えたプロファイルを，後で Restore に変えてから読み込むと，消えるはずのログインが戻る（設定が全体で 1 つのため）．前回の終了の時の設定で決める形に直す（session-cookies-2，Codex medium）．前の版に戻した時の限界も塞がる．起動の停止と，Restore でログインが続かない道は見つからず．sessionStorage は TASK-310

2026-12-29: 直しが届いた（session-cookies-2，c4ee6d207）．前回の終了の時と今の両方が Restore の時だけ残す（profile.exit_type に記録）．親が差分を読んだ．エンジンの build と browser test 12 件（25 段階）を流している

2026-12-29: browser test 12 件（25 段階）が合格（c4ee6d207，Chromium 159）．0.0.16 の束に入れた．残り: settings-general と，VM での確認

2026-12-29: 実際のアプリで確認（upgrade-0016，候補 e5195f325）: Restore の⌘Q を 2 回続けても 2 つのプロファイルのログインが続き，窓とタブの数も同じ．Open a new window，閲覧データの消去，プライベート，後から Restore に変更，0.0.15 に戻して再更新では戻らない．更新で失われたデータは無し（3 経路）．強制終了の後は Open a new window でも残る（Chromium の復旧の動き）

2026-12-29: ��#1: docs/reviews/2026-12-29-session-cookies.ja.md．#2 と #3: 実際のアプリの 8 段階（upgrade-0016）
<!-- SECTION:NOTES:END -->
