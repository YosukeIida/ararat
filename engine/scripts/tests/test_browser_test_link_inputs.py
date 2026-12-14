from pathlib import Path
import runpy
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "browser-test-link-inputs.py"


class BrowserTestLinkInputsTest(unittest.TestCase):
    def test_reports_every_owner_of_a_missing_definition(self):
        entries = b"""category.o: header U 0 0
url.o: header U 0 0
category.o: present U 0 0
impl.a[impl.o]: present T 0 0
url.o: present U 0 0
url.o: optional w 0 0
"""
        unresolved = runpy.run_path(str(SCRIPT))["unresolved_objects"]
        self.assertEqual(unresolved(entries.splitlines()), {b"header": {b"category.o", b"url.o"}})
