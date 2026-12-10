from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[3]


class ProfileDeleteRegistrationTest(unittest.TestCase):
    def test_profiledelete_is_admitted_and_dispatched(self):
        fixture = (ROOT / "macos/Sources/Ararat/ProfileDeleteFixture.swift").read_text()
        engine = (ROOT / "engine/ararat/ararat_main.mm").read_text()
        launcher = (ROOT / "macos/Sources/Ararat/main.swift").read_text()

        self.assertIn('static let mode = "profiledelete"', fixture)
        self.assertIn('browser_check = browser_check || name == "profiledelete";', engine)
        self.assertRegex(launcher, r"ProfileDeleteFixture\.mode\]\.contains\(checkName\) \{ return \}")
        self.assertRegex(launcher, r"checkName == ProfileDeleteFixture\.mode \{ browserCheckMode = checkName \}")
