#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""List the interface methods the series adds, removes or changes, and every
class in the Chromium tree that implements those interfaces without
following the change.

Usage: patched-interface-implementers.py APPLIED SEARCH

APPLIED is a git checkout whose HEAD is pristine and whose working copy has
the series applied (the tree apply writes, or an isolated copy of it). SEARCH
is the full Chromium src tree that rg scans for implementers; a file the
series touches is read from APPLIED instead. Both are only read.

Per method it prints the implementers that are not plainly ok: MISSING (a
pure or mojom method not implemented), STALE (an override of a removed method,
or of a changed one with the old parameter count), CHECK (a changed mojom or
gmock method, to compare by hand) and same-name (a class that already had a
method of the new name). Exit status 1 when any is MISSING, STALE or CHECK.
"""

from pathlib import Path
import os
import re
import subprocess
import sys

REPO = Path(__file__).resolve().parents[2]
PATCHES = Path(os.environ.get("ARARAT_PATCHES", REPO / "engine/patches"))

CLASS_RE = re.compile(r"\b(?:class|struct)\s+(?:[A-Z_]+_EXPORT\s+|\[\[[^\]]*\]\]\s+)*(\w+)")
MOJOM_IFACE_RE = re.compile(r"^\s*interface\s+(\w+)")
TESTISH = re.compile(r"(test|fake|mock|stub)", re.I)


def series():
    for line in Path(os.environ.get("ARARAT_SERIES", PATCHES / "series")).read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            yield line


def git_show(tree, rel):
    r = subprocess.run(["git", "-C", tree, "show", f"HEAD:{rel}"],
                       capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else ""


BOUNDARY = re.compile(r"([;{}]|^\s*(public|protected|private)\s*:)\s*$")


def code(line):
    return re.sub(r"//.*", "", line).rstrip()


def statement_at(lines, idx):
    """The whole declaration around line idx, as (first line, text)."""
    start = idx
    while start > 0:
        prev = lines[start - 1]
        if not code(prev).strip() or prev.lstrip().startswith("#") or BOUNDARY.search(code(prev)):
            break
        start -= 1
    end = idx
    while end < len(lines) - 1 and end - idx < 15 and not BOUNDARY.search(code(lines[end])):
        end += 1
    return start, " ".join(code(l).strip() for l in lines[start:end + 1])


def file_blocks(patch_text):
    """Yield (path, sign, [lines]) for each run of +/- lines in the patch."""
    path, run, sign = None, [], None
    for line in patch_text.splitlines():
        if line.startswith("+++ "):
            p = line[4:].strip()
            if p != "/dev/null":
                path = re.sub(r"^b/", "", p)
            continue
        if line.startswith("--- "):
            p = line[4:].strip()
            if p != "/dev/null":
                path = re.sub(r"^a/", "", p)
            continue
        s = line[:1]
        if s in "+-" and path:
            if s != sign and run:
                yield path, sign, run
                run = []
            sign = s
            run.append(line[1:])
        else:
            if run:
                yield path, sign, run
            run, sign = [], None
    if run:
        yield path, sign, run


def enclosing(lines, idx, mojom):
    """Name of the interface or class around line idx."""
    depth = 0
    for i in range(idx, -1, -1):
        l = code(lines[i])
        if i != idx:
            depth += l.count("}") - l.count("{")
        if depth < 0:
            if mojom:
                m = MOJOM_IFACE_RE.search(lines[i])
                return m.group(1) if m else None
            m = list(CLASS_RE.finditer(" ".join(lines[max(0, i - 3):i + 1])))
            return m[-1].group(1) if m else None
    return None


def params(decl, name):
    """Parameter count of name's declaration, or None."""
    m = re.search(rf"\b{name}\s*\(", decl)
    if not m:
        return None
    depth, n, seen = 1, 0, False
    for ch in decl[m.end():]:
        if ch in "(<[{":
            depth += 1
        elif ch in ")>]}":
            depth -= 1
            if depth == 0:
                break
        elif ch == "," and depth == 1:
            n += 1
        elif not ch.isspace():
            seen = True
    return n + 1 if seen else 0


def method_name(decl, mojom):
    if mojom:
        m = re.match(r"\s*(\w+)\s*\(", decl)
        return m.group(1) if m else None
    if not re.search(r"\bvirtual\b|\boverride\b|=\s*0\s*;", decl):
        return None
    m = re.search(r"(~?\w+)\s*\(", decl)
    return m.group(1) if m else None


def changes(applied):
    """(patch, kind, iface, method, is_mojom, path, params) per added, removed
    or changed method; params is the new parameter count of a changed one."""
    out = []
    for rel in series():
        text = (PATCHES / rel).read_text(errors="replace")
        per = {}
        for path, sign, run in file_blocks(text):
            mojom = path.endswith(".mojom")
            if not (mojom or path.endswith(".h")):
                continue
            src = (Path(applied) / path).read_text(errors="replace") \
                if sign == "+" and (Path(applied) / path).exists() else \
                git_show(applied, path) if sign == "-" else ""
            lines = src.splitlines()
            done = set()
            for changed in run:
                if not code(changed).strip() or changed.lstrip().startswith("#"):
                    continue
                for idx in (i for i, l in enumerate(lines) if l == changed):
                    start, decl = statement_at(lines, idx)
                    if start in done:
                        continue
                    done.add(start)
                    name = method_name(decl, mojom)
                    iface = name and enclosing(lines, start, mojom)
                    if not iface or name == iface or name == "~" + iface:
                        continue
                    pure = mojom or bool(re.search(r"=\s*0\s*;", decl))
                    over = bool(re.search(r"\boverride\b", decl))
                    per.setdefault((path, iface, name), {})[sign] = \
                        (pure, over, params(decl, name))
        for (path, iface, name), d in per.items():
            plus, minus = d.get("+"), d.get("-")
            if (plus or minus)[1]:
                continue
            if plus and minus:
                kind = "changed"
            elif plus:
                kind = "added-pure" if plus[0] else "added-virtual"
            else:
                kind = "removed"
            out.append((rel, kind, iface, name, path.endswith(".mojom"), path,
                        plus[2] if plus else None))
    return out


def rg(pattern, root):
    r = subprocess.run(["rg", "-n", "--no-heading", "-g", "*.{h,cc,mm}",
                        "-g", "!out/**", "-e", pattern, "."],
                       cwd=root, capture_output=True, text=True)
    for line in r.stdout.splitlines():
        f, n, rest = line.split(":", 2)
        yield f[2:] if f.startswith("./") else f, int(n), rest


def class_at(text, lineno):
    """Class whose base list holds line lineno, with its body text."""
    lines = text.splitlines()
    for i in range(lineno - 1, max(-1, lineno - 8), -1):
        m = list(CLASS_RE.finditer(lines[i]))
        if m:
            start = i
            name = m[-1].group(1)
            break
    else:
        return None, ""
    body, depth, opened = [], 0, False
    for l in lines[start:]:
        body.append(l)
        c = re.sub(r"//.*", "", l)
        depth += c.count("{") - c.count("}")
        opened = opened or "{" in c
        if opened and depth <= 0:
            break
    return name, "\n".join(body)


def implementers(base, mojom, search, applied, touched, seen=None):
    """Yield (class, file, line, body, chain) deriving from base, transitively."""
    seen = seen if seen is not None else set()
    q = r"([\w:]*::)?mojom::(blink::)?" if mojom else r"([\w:]*::)?"
    pat = rf"(public|protected|private)\s+(virtual\s+)?{q}{base}\b\s*(<[^>]*>)?\s*([,{{]|$)"
    for f, n, _ in rg(pat, search):
        if mojom and re.search(rf"{base}InterceptorForTesting", f):
            continue
        root = applied if f in touched else search
        p = Path(root) / f
        if not p.exists():
            continue
        name, body = class_at(p.read_text(errors="replace"), n)
        if not name or (name, f) in seen or name.endswith("InterceptorForTesting"):
            continue
        seen.add((name, f))
        yield name, f, n, body


def main():
    applied, search = sys.argv[1], sys.argv[2]
    touched = set(subprocess.run(
        ["git", "-C", applied, "diff", "--name-only", "HEAD"],
        capture_output=True, text=True).stdout.split())
    bad = 0
    for rel, kind, iface, name, mojom, path, count in changes(applied):
        print(f"# {rel}: {kind} {iface}.{name} ({path})")
        found = ok = 0
        frontier = [(iface, mojom)]
        visited = set()
        while frontier:
            base, is_mojom = frontier.pop()
            for cls, f, n, body in implementers(base, is_mojom, search, applied,
                                                touched, visited):
                found += 1
                has = re.search(rf"\b{name}\b", body) is not None
                decl = re.search(rf"\b{name}\s*\([^;{{]*", body)
                over = decl is not None and re.search(r"\boverride\b", decl.group(0))
                if kind == "added-pure":
                    verdict = "ok" if has else "MISSING"
                elif kind == "removed":
                    verdict = "STALE" if over else "ok"
                elif kind == "changed":
                    if not has:
                        verdict = "ok"
                    elif mojom or not decl:
                        verdict = "CHECK"
                    else:
                        verdict = "ok" if params(decl.group(0), name) == count else "STALE"
                else:
                    verdict = "same-name" if has else "ok"
                if kind in ("removed", "changed") or verdict == "MISSING":
                    frontier.append((cls, False))
                test = "test" if TESTISH.search(f) or TESTISH.search(cls) else "prod"
                if verdict in ("MISSING", "STALE", "CHECK"):
                    bad += 1
                if verdict == "ok":
                    ok += 1
                else:
                    print(f"  {verdict:9} {test:4} {cls} {f}:{n}")
        print(f"  {found} implementers, {ok} ok")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
