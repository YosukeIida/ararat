from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "browserview-gaps.py"


class BrowserViewGapsTest(unittest.TestCase):
    def test_only_new_unchecked_uses_are_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            old, new = Path(tmp) / "old", Path(tmp) / "new"
            for root in (old, new):
                (root / "chrome/browser").mkdir(parents=True)
            path = Path("chrome/browser/bubble.cc")
            prior = "SidePanelUI::From(browser)->Show();\n"
            (old / path).write_text(prior)
            (new / path).write_text("\n" + prior + """
auto* view = BrowserView::GetBrowserViewForBrowser(browser);
if (view) view->Show();
""")
            cmd = [sys.executable, SCRIPT, old, new]
            self.assertEqual(subprocess.check_output(cmd), b"")
            with (new / path).open("a") as f:
                f.write("""auto* view = BrowserView::GetBrowserViewForBrowser(browser);
auto* control = view->toolbar_button_provider();
ToolbarButtonProvider::From(browser)
    ->GetAppMenuControl();
SidePanelUI::From(browser)->Show();
""")
            result = subprocess.run(cmd, text=True, capture_output=True)
            self.assertEqual(result.returncode, 1)
            self.assertCountEqual([line.split(":")[1] for line in result.stdout.splitlines()],
                                  ["6", "8", "10"])
