---
id: TASK-268
title: HTTP でしか開けないサイトの警告など，タブに付くダイアログを出すと落ちる可能性がある
status: Done
assignee: []
created_date: '2026-12-27T02:53:36Z'
updated_date: '2026-12-27T07:56:40Z'
labels: []
dependencies: []
priority: high
ordinal: 274000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: Ararat の窓では BrowserElementsViews が初期化されず，TabDialogManager::GetHostWidget が null を返す．CreateAndShowDialog は CHECK(host) で必ず止まる．
なぜ: 既定で有効な「HTTPS で開けない時の警告」がこの経路を通る．通常の窓でも，HTTP だけのサイトを開くとアプリごと落ちる可能性がある（コードを読んだ判断で，再現は未確認）．
終わり: 警告が正しい位置に出て，続行と戻るが動く．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 HTTPS の無い公開ホスト名の HTTP サイトを，通常の窓とプライベートの窓で開いても落ちず，警告から続行と戻るができる
- [x] #2 Little Window，Peek，分割でも同じ操作で落ちない
- [x] #3 FedCM の選択画面が，ページの右上（bubble）と中央（modal）に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の調査: https_only_mode_tab_helper.cc の DidFinishNavigation → ask_before_http_dialog_controller.cc:248 → tab_dialog_manager.cc:304 の CHECK(host)．kHttpsFirstBalancedModeAutoEnable，kHttpsFirstDialogUi，プライベート用の pref は既定で有効で，Ararat の patch に変更は無い．localhost や IP アドレスは昇格の対象外になり得るので，検査は公開の形のホスト名で行う．同じ入口を使う物: 漏えいパスワードの警告，住所の編集，カードの認証，ChromeWebUIDialog．直しの候補は，AraratBrowserWindow の widget の root view で BrowserElementsViewsImpl を Init し，閉じる時に TearDown すること（1 か所で全部に効く）．FedCM は GetHostWidget が null だと位置を決めずに出すので，落ちなくても場所がずれる見込み．まず今の版で再現させる．

2026-12-27: 直しの準備は Codex（tab-dialog）．今の版での再現は，preview.6 の全 VM の後に VM で行う．再現したら 265，267 と同じエンジンの build に入れる

2026-12-27: preview.6 の候補（205d4bfc）で再現した（data/crash-repro/result.md）．通常，プライベート，Little Window，Peek の全部で，リンクでも直接入力でも落ちる．直接入力した通常の窓は，起動のたびにタブが戻って落ち続ける（4 回中 4 回）．サイトに届かない状態なら起動できる．直しは a19fb7a0．次の Preview に必ず入れる

2026-12-27: VM で，通常，プライベート，Little Window，Peek，分割の全部で落ちず，戻ると続行が動いた．FedCM の位置も合格．最終候補（pstack/easy-sync-review/work）に入っている．Swift 1,629 件合格．中継の全件と VM の確認中で，合格したら 0.0.11-preview.7 と 0.0.11 に入る

2026-12-27: 自動の検査 dialogs（C1/C2）と全 VM に合格し，develop に統合した．漏えいパスワードの警告は，Google への照会が要るため未確認
<!-- SECTION:NOTES:END -->
