# Check the sidebar offline

Use uv with a local Python 3 and a desktop browser. From the repository root run

```sh
uv run --offline --no-project python specs/001-sidebar/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

Expect 127 screens and 150 transitions. Open [Flows](mock/index.html) offline. Select a flow title, then Play on each starting screen. Each example has independent data.

1. Compare Home → More → Reload with W200 and W232. Select Reef in Split and reload. Only Reef shows a spinner. Compare Min, W178 and Wide for two, three and four columns.
2. In Today follow Clear through hover and press, then choose Undo. Both rows return dimmed in order. Compare PinHover → Unloaded with OffHover → Removed. Only the latter loses the row.
3. Compare Dense with Dock. Eleven dots share the dock with one active glyph in the dense case. Fold Surveys in Child and check that Dune map stays at depth three.
4. In Components select a split segment and inspect its layers. Compare the gap and corners with Tokens and the [UI contract](contracts/sidebar.md). Timing and live page effects require the app.

After changing [shared tokens](../mock_tokens.py) or [components](../mock_components.py), regenerate each affected mock before running the checker. CI runs the checker after `check-conventions.py` on the committed HTML.

The checker reads the generated Tokens pages under `specs/*/mock/` and skips Stage 1. Reuse the same names for shared colours and type roles, and the same usage labels for spacing and radii. The checker compares values as exact strings, so `#FFF` and `#ffffff` differ. To check a pair explicitly, pass both HTML paths. A conflicting value reports both files and exits with status 1.
