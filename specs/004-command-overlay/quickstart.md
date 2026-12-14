# Check the overlays offline

[日本語](quickstart.ja.md) · [Plan](plan.md) · [Contract](contracts/command-overlay.md)

Run at the repository root with uv and a local Python 3. Open [Flows](mock/index.html) offline. Start each example at its link. Click a field for sample input, a hint for a key or the page for elapsed time.

```sh
uv run --offline --no-project python specs/004-command-overlay/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

1. SC-001 · In [Hover](mock/index.html#Hover) press ↩ Open to search. Repeat and click Reef survey to switch. In [Query](mock/index.html#Query) select with the arrows and advance once. Check that reef.test/survey survives the refresh. Esc returns to Reading. In [Hold](mock/index.html#Hold) cycle twice and release Control to select the pin.
2. SC-002 · Enter text in [Find](mock/index.html#Find). Advance twice to see the spinner and 1 of 3. Click the field twice for 1 of 1 and Not found. Close while [pending](mock/index.html#Pending). Retry [DNS](mock/index.html#DNS) twice. Choose Close Tab in [PinCrash](mock/index.html#PinCrash) and check that Harbour log remains.
3. SC-003 · In [Little](mock/index.html#Little) open the chevron, filter and select Range. Compare the Today row with [refusal](mock/index.html#Refusal) after ⌘O. Close the last [private tab](mock/index.html#Private). From [Clear](mock/index.html#Clear) and [BatchProposal](mock/index.html#BatchProposal) copy a link, choose Edit and undo. Repeat and advance five seconds instead. Check that Undo disappears.

In Components select Notifications and compare both Link copied examples in Layers and Inspect with Tokens. Verify audio, live timers, page identity and the absence of private history and Archive entries separately in the app.
