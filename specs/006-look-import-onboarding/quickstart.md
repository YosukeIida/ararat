# Check Looks and import

[日本語](quickstart.ja.md) · [Plan](plan.md) · [Evidence](research.md)

From the repository root, regenerate twice and compare the HTML.

```sh
export SPECIFY_FEATURE_DIRECTORY=specs/006-look-import-onboarding
mkdir -p .scratch
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cp "$SPECIFY_FEATURE_DIRECTORY/mock/index.html" .scratch/first-f.html
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cmp .scratch/first-f.html "$SPECIFY_FEATURE_DIRECTORY/mock/index.html"
uv run --offline --no-project python specs/check-mock-tokens.py specs/*/mock/index.html
```

Open [Flows](mock/index.html) offline. Use Play to follow the examples. Tap a point to complete the sampled gesture and tap progress to advance. In Components select a layer and compare Inspect with Tokens. Check the 340 × 300 pt field and 16 pt horizontal button padding.

1. SC-001 · From [Harbor](mock/index.html#Sidebar), try the name and dock menus. From [Appearance](mock/index.html#Appearance), open Look and the highlighted swatch. Compare dismissing a drag with releasing it. In [Options](mock/index.html#Options), cancel and then confirm. Compare [partial failure](mock/index.html#Mixed).
2. SC-002 · From [General](mock/index.html#General) and [Commands](mock/index.html#Command), test all eight combinations. Only the empty set disables Import. Compare [repeat](mock/index.html#GRepeat3), [missing sidebar](mock/index.html#GUnreadable) and [optional warning](mock/index.html#GSibling).
3. SC-003 · Close [progress](mock/index.html#GSetWork7). Reopen during work or advance while hidden. Deny the simulated prompt, keep the default and reopen. Compare the six totals and skipped steps with the [command report](mock/index.html#CDenied7). Continue clears the result. Not Now skips the default request.

The mock illustrates the initial focus ring. In the product, check keyboard and accessibility focus on Cancel, no writes on Cancel or Escape and restored editor controls after either decision. The mock uses fictional profiles. Product checks use fixtures in `OnboardingTests`, `ArcImportTests` and `ArcImportFilesTests`. Offline clicks cannot establish native rendering, persistence, system consent or VM results.
