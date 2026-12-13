# Check page actions offline

[日本語](quickstart.ja.md) · [Plan](plan.md) · [Contract](contracts/page-site.md)

Run at the repository root with uv and a local Python 3. Open [Flows](mock/index.html) offline. Click in Play to advance gestures and timers. Each link loads an independent example.

```sh
uv run --offline --no-project python specs/003-page-site/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

1. SC-001 · [Three](mock/index.html#Three) → drag edge → right-click first tile → Unpin → drag edge. Check that two pins return. In [Secure](mock/index.html#Secure) run Fern. In [Host](mock/index.html#Host) copy and check the tick.
2. SC-002 · [Waiting](mock/index.html#Waiting) → focus the right pane → Esc. Only that pane dims before dismissal. In [AnotherRequest](mock/index.html#AnotherRequest) block twice. In [Tools](mock/index.html#Tools) select a region and release. Compare [FailureTools](mock/index.html#FailureTools) → full page.
3. SC-003 · Open Library in [Finished](mock/index.html#Finished) and [InterruptedDock](mock/index.html#InterruptedDock). Both dots clear. In [Library](mock/index.html#Library) search and Clear Shown. Clear search to see the active row. Compare [Compact](mock/index.html#Compact) at 600 pt with the 667 pt layout threshold.

In Components select a permission button. Compare Layers and Inspect with Tokens. Play simulates the clipboard, files and engine. Verify document identity, profile isolation, saved files and capture support in product tests.
