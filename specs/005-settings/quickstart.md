# Check Settings offline

[日本語](quickstart.ja.md) · [Plan](plan.md) · [Contract](contracts/settings.md)

Run from the repository root with a local Python installation managed by uv. Compare two runs and check every generated page.

```sh
export SPECIFY_FEATURE_DIRECTORY=specs/005-settings
mkdir -p .scratch
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cp "$SPECIFY_FEATURE_DIRECTORY/mock/index.html" .scratch/settings-first.html
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cmp .scratch/settings-first.html "$SPECIFY_FEATURE_DIRECTORY/mock/index.html"
uv run --offline --no-project python specs/check-mock-tokens.py specs/*/mock/index.html
```

## Play

Open [General](mock/index.html#General) offline. Click a field for sample text or the right edge for scrolling. Click a waiting state to advance. Rail links open independent examples.

1. SC-001. Search for width, select Sidebar width and clear the query. Check the 173 pt explanation. Compare [the first match](mock/index.html#Tested) with [fallback](mock/index.html#Fallback). Check the profile name in [Profiles](mock/index.html#Profiles).
2. SC-002. From [Site](mock/index.html#Site) cancel Clear… and then confirm it. In [Extensions](mock/index.html#EmptyExtensions) check that Install becomes unavailable. Compare [refusal](mock/index.html#Denied) with [filtered detail](mock/index.html#FilteredDetail). Go Back twice. In [Edited](mock/index.html#Edited) try Back and Keep Editing, then Hide and discard only the changed password. Confirm the name remains edited.
3. SC-003. Defer [the merge](mock/index.html#Merge), review again and approve. Compare [paused](mock/index.html#Paused) and [restored](mock/index.html#Restored). Retry [a failed check](mock/index.html#Failed). Advance through the available update title and progress to [Ready](mock/index.html#Ready).

Close Play. In Components select a card and its row in Layers. Inspect the 12 pt corner and the highlighted row’s 3 pt inset. In Tokens check colour, type, spacing and radius.

## Product checks

Use disposable profiles and fictional data in the product tests. Verify keyboard navigation, heading animation, profile isolation, actual deletion scope and authentication there. Use separate Macs for pairing, recovery and edit retention during a pause. Confirm restart availability across all ten update states. Play simulates these outcomes and never invokes external services.
