import re
import subprocess
import sys
from pathlib import Path


root = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[2])
files = [
    name
    for name in subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z"], capture_output=True, text=True, check=True
    ).stdout.split("\0")
    if name
]
tracked = set(files)
errors = []

UNTRANSLATED = re.compile(r"docs/HANDOVER\.md|docs/reviews/PENDING\.md|docs/reviews/.*-codex\.md")
for name in files:
    if name.endswith(".md") and not name.endswith(".ja.md") and not UNTRANSLATED.fullmatch(name):
        if name[:-3] + ".ja.md" not in tracked:
            errors.append(f"{name}: no Japanese translation {name[:-3]}.ja.md")

CODE = {".swift", ".rs", ".h", ".c", ".cc", ".m", ".mm", ".py", ".sh", ".rb", ".js", ".mjs",
        ".gn", ".toml", ".yml", ".yaml", ".nix", ".jq", ".patch"}
VENDORED = ("engine/patches/ungoogled/",)
CJK = re.compile(r"[　-ヿ㐀-䶿一-鿿＀-￯]")
# shortcut: strips one-line quoted literals only, so Japanese inside a multiline string
# literal is reported too; parse each language's strings if one ever needs that.
LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'')
for name in files:
    path = root / name
    if name.startswith(VENDORED) or not path.is_file():
        continue
    text = path.read_text(encoding="utf-8", errors="replace")
    if Path(name).suffix not in CODE and not text.startswith("#!"):
        continue
    for number, line in enumerate(text.splitlines(), 1):
        if CJK.search(LITERAL.sub("", line)):
            errors.append(f"{name}:{number}: Japanese outside a string literal; write comments in English")

if errors:
    print("\n".join(errors), file=sys.stderr)
sys.exit(1 if errors else 0)
