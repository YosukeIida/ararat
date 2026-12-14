import json
import re
import sys
from pathlib import Path


def tokens(path):
    html = path.read_text(encoding="utf-8")
    page = html.partition('id="sf-tokens"')[2].partition("</section>")[0]
    if not page:
        if 'id="sf-components"' in html or 'id="sf-tokens"' in html:
            raise ValueError(f"{path}: missing Tokens page")
        return
    match = re.search(r'id="sf-colors">(.+?)</script>', html)
    if not match:
        raise ValueError(f"{path}: missing sf-colors")
    inspector = json.loads(match[1])
    groups = re.split(r"<h2 [^>]*>([^<]+)</h2>", page)[1:]
    if groups[::2] != ["Colour", "Type", "Spacing", "Radius"]:
        raise ValueError(f"{path}: incomplete token groups")
    colors = {}
    for group, block in zip(groups[::2], groups[1::2]):
        rows = re.findall(r"<div [^>]*>(.*?)</div>", block)
        if not rows:
            raise ValueError(f"{path}: empty {group}")
        for row in rows:
            fields = re.findall(r"<span [^>]*>([^<]+)</span>", row)
            if group == "Colour":
                name, value, use = fields
                colors[name] = value
            elif group == "Type":
                name, value = fields
            else:
                value, name = fields
            yield (group, name), value
    if colors != inspector:
        raise ValueError(f"{path}: inspector colours differ from Tokens")


def check(paths):
    seen = {}
    for path in paths:
        for key, value in tokens(path):
            expected, source = seen.setdefault(key, (value, path))
            if expected != value:
                raise ValueError(f"{key}: {path} has {value}, {source} has {expected}")
    if not seen:
        raise ValueError("No Stage 2 tokens found")
    print(f"{len(seen)} distinct tokens checked")


if __name__ == "__main__":
    paths = list(map(Path, sys.argv[1:])) or sorted(Path(__file__).parent.glob("*/mock/index.html"))
    try:
        check(paths)
    except ValueError as error:
        sys.exit(str(error))
