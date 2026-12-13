# 判断と根拠

[English](research.md) · [計画](plan.ja.md) · [決定事項](spec.ja.md) · [照合記録](../../docs/mock-parity.ja.md)

VM検査9zzzb（`94854797`）ではmacOS 27.2.1と26.4でテストデータを用いてSQ-1〜4を確認した．以下にその記録を示す．モックからOSへの依頼は行わない．

| 決定 | 理由と確認結果 |
|---|---|
| SQ-1 · [項目の選択](mock/index.html#GPick7) | どちらの入口でも取り込み元はArcに決まるため，Welcomeと取り込み元の確認を省く（`entry_direct_selection`）．通常版はArcがなければ両方の入口を隠す（`ArcImport.swift`で確認）．表示後にArcが消えた場合は，復旧後の再試行で選択に戻る（`absent_retry_to_selection`）． |
| SQ-2 · [非表示中の完了](mock/index.html#GFinishedDone7) | 二重の取り込みを防ぐため，窓を隠しても進捗と結果を保持する（`hidden_progress_reopen`，`hidden_done_reopen`）．Continueで結果を破棄する（`continue_clears`）．既定ブラウザーの変更を模擬した依頼は1回であった（`default_request_once`）．⌘Qの動作は変えない． |
| SQ-3 · [報告](mock/index.html#GSibling) | 任意ファイルのエラーで取り込みを中断する必要はない．未対応のバージョンのキーバインドファイルはWorkspaceの報告にだけ載った（`optional_in_report_only`）．任意ファイルがなければ警告しないことはコードで確認した． |
| SQ-4 · [再試行](mock/index.html#GUnreadable) | サイドバーのファイルがないだけでは起動履歴は分からない．理由を残し，Arcを一度開いてから再試行するよう案内する（`missing_sidebar_hint`）． |
| SQ-5 · [上書きの確認](mock/index.html#OptionsConfirm) | 全スペースの外観を上書きすると元に戻せないため，取消時には書き込まない．[LookPopover.swift](../../macos/Sources/AraratUI/LookPopover.swift)は編集画面で上書きを確認する．9zzzf（`ee8e3c93`）でCancelとEscapeの後に保存内容が変わらず，承認後には全スペースに適用された． |

[LookEditorModel.swift](../../macos/Sources/AraratUI/LookEditorModel.swift)の選択領域は幅380 ptの中の340×300 ptである．短辺の半分が円の半径150 ptで，ハンドルの最大半径は16 pt内側の134 ptになる．リセット直後の点はU20の0個に対しSwiftでは1個である．[対応表](../../docs/research/mock-values.json)が示す14 ptの出典はU20の`F-Onboarding.dc.html`の39行目にある`.ob-btn { padding: 0 14px }`である．Arcで実測した値かどうかは未確認である．[OnboardingWindow.swift](../../macos/Sources/AraratUI/OnboardingWindow.swift)とモックでは左右に各16 ptを取る．
