# Decisions and evidence

[日本語](research.ja.md) · [Plan](plan.md) · [Decisions](spec.md) · [Parity ledger](../../docs/mock-parity.md#review-ledger)

VM run 9zzzb at `94854797` covered SQ-1–4 on macOS 27.2.1 and 26.4 with fixtures. The evidence below comes from that run. The mock makes no system requests.

| Decision | Reason and evidence |
|---|---|
| SQ-1 · [Selection](mock/index.html#GPick7) | Both entries already identify Arc. Skip Welcome and Source (`entry_direct_selection`). The release build hides both entries without Arc (`ArcImport.swift`, source check). If Arc disappears after discovery, retry returns to selection once available (`absent_retry_to_selection`). |
| SQ-2 · [Hidden completion](mock/index.html#GFinishedDone7) | Reopening must not duplicate work. Both progress and the result survive hiding (`hidden_progress_reopen`, `hidden_done_reopen`). Continue releases the result (`continue_clears`). The simulated default request ran once (`default_request_once`). Closing a window leaves ⌘Q unchanged. |
| SQ-3 · [Report](mock/index.html#GSibling) | An optional error need not interrupt a workspace import. Only the report showed an unsupported key bindings version (`optional_in_report_only`). Missing optional files stay silent (source check). |
| SQ-4 · [Retry](mock/index.html#GUnreadable) | A missing sidebar does not establish launch history. Keep the reason and suggest opening Arc once before retrying (`missing_sidebar_hint`). |
| SQ-5 · [Confirmation](mock/index.html#OptionsConfirm) | Overwriting every Look has no undo. Cancel must write nothing. [LookPopover.swift](../../macos/Sources/AraratUI/LookPopover.swift) asks for confirmation in the editor. In 9zzzf (`ee8e3c93`), Cancel and Escape preserved the saved Looks. Confirmation applied the Look to all spaces. |

[LookEditorModel.swift](../../macos/Sources/AraratUI/LookEditorModel.swift) sets a 340 × 300 pt field inside a 380 pt editor. Half the shorter side gives a 150 pt disc radius. A 16 pt inset limits the handle to 134 pt. Reset starts with one point where U20 shows zero. The [mapping](../../docs/research/mock-values.json) identifies U20 `F-Onboarding.dc.html` line 39, `.ob-btn { padding: 0 14px }`, as the source of the 14 pt inset. Its provenance as an Arc measurement is unverified. [OnboardingWindow.swift](../../macos/Sources/AraratUI/OnboardingWindow.swift) and the mock use 16 pt per side.
