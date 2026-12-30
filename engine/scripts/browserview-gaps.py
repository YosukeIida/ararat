#!/usr/bin/env python3
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

lookup = (r"BrowserView::GetBrowserViewForBrowser|ToolbarButtonProvider::From|"
          r"SidePanelUI::From|new_tab_footer::NewTabFooterController::From|toolbar_button_provider")
call = rf"(?:{lookup})\s*\((?:[^();{{}}]|\([^();{{}}]*\))*\)"
use = re.compile(
    rf"{call}\s*->\s*\w+|CHECK_DEREF\(\s*{call}\s*\)|"
    rf"\b(\w+)\s*=\s*{call}\s*;\s*(?:CHECK(?:_NE)?\(\1(?:, nullptr)?\)|"
    rf"(?:return |[\w* ]+ = )?\s*\1->\w+)"
)


def sites(root):
    hits = defaultdict(list)
    files = subprocess.run(
        ["grep", "-rlE", "--include=*.cc", "--include=*.mm", "--include=*.h", "--exclude=*test*",
         *(f"--exclude-dir={name}" for name in ("*test*", "ash", "android", "chromeos")),
         lookup, "chrome/browser"], cwd=root, capture_output=True, text=True)
    if files.returncode not in (0, 1):
        sys.exit(files.stderr)
    for path in sorted(files.stdout.splitlines()):
        source = re.sub(r"//[^\n]*", "", (root / path).read_text())
        for match in use.finditer(source):
            site = path, " ".join(match.group().split())
            hits[site].append(source.count("\n", 0, match.start()) + 1)
    return hits


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit("usage: browserview-gaps.py [OLD_SRC] SRC")
    old = sites(Path(sys.argv[1])) if len(sys.argv) == 3 else defaultdict(list)
    added = False
    for site, lines in sites(Path(sys.argv[-1])).items():
        for line in lines[len(old[site]):]:
            print(f"{site[0]}:{line}: {site[1]}")
            added = True
    sys.exit(added and len(sys.argv) == 3)
