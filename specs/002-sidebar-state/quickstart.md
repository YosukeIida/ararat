# Check window states offline

[日本語](quickstart.ja.md) · [Contract](contracts/sidebar-state.md)

Run these commands from the repository root with uv and a local Python 3.

```sh
uv run --offline --no-project python specs/002-sidebar-state/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

Open [Flows](mock/index.html) offline in a desktop browser. Select a flow title and use Play. Click to advance timed steps. Each starting screen resets the sample.

1. In [Hidden](mock/index.html#Hidden) click the left edge and advance twice. Open Coast and dismiss outside. Compare the page frame. In [Full](mock/index.html#Full) reveal the sidebar and check that the hint disappears. Exit to Browser. Compare Video → Page → Video.
2. In [Press](mock/index.html#Press) drag Harbour to F in the dock. Release and advance. The original order returns. In Pair choose Reef and drag the divider. Check the host and ring. In Start choose + and New Space. Enter Ridge and submit. After failure retry once. Only one Ridge appears.
3. In [Browse](mock/index.html#Browse) open Library. Click search three times to see two hits, no match and the full list. Click Wind map to simulate hover, then restore it. In ProfileWindows retry. Only the two Coast banners disappear.
4. In Components inspect the Archive footer and the creation form. Compare their layers with Tokens. The footer ends 12 pt above the dock.

The [model](data-model.md) describes stored data. Play cannot verify persistence, announcements or real elapsed time.
