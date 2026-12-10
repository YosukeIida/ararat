#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Find browser_tests references to missing implementations before linking.

Usage: browser-test-link-inputs.py CHROMIUM_OUT

Requires a generated macOS arm64 Ninja graph and compiled inputs. Compares
strong references in objects and static archive members with all link-input
definitions. SDK exports and linker-synthesized symbols are excluded. Archive
members and pre-LTO references can be dead; inspect each reported candidate.
Prints source, symbol and exits 1 for candidates, 2 for a failed tool.
"""

import argparse
from collections import defaultdict
from pathlib import Path
import shlex
import subprocess


def symbols(out, files, *options):
    nm = out / "../../third_party/llvm-build/Release+Asserts/bin/llvm-nm"
    for start in range(0, len(files), 64):
        command = [nm, "--quiet", "--no-sort", "-g", *options, *files[start:start + 64]]
        with subprocess.Popen(command, cwd=out, stdout=subprocess.PIPE) as process:
            yield from process.stdout
            if process.wait():
                raise SystemExit(2)


def query(out, targets):
    ninja = out / "../../third_party/ninja/ninja"
    result = subprocess.run([ninja, "-C", out, "-t", "query", *targets],
                            stdout=subprocess.PIPE, text=True)
    if result.returncode:
        raise SystemExit(2)
    return result.stdout.splitlines()


def unresolved_objects(entries):
    references = defaultdict(set)
    defined = set()
    for line in entries:
        owner, entry = line.rstrip().split(b": ", 1)
        name, kind, *_ = entry.rsplit(None, 3)
        if name in defined:
            continue
        if kind == b"U":
            references[name].add(owner)
        elif kind not in (b"w", b"v"):
            defined.add(name)
            references.pop(name, None)
    return references


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    out = parser.parse_args().out.resolve()
    graph = query(out, ["browser_tests"])
    inputs = [line.strip().removeprefix("| ").removesuffix(".TOC")
              for line in graph[2:graph.index("  outputs:")]
              if not line.strip().startswith("|| ")]
    objects = [path for path in inputs if path.endswith((".o", ".a"))]
    libraries = [path for path in inputs if path.endswith((".dylib", ".rlib"))]
    if not objects or not libraries or graph[1] != "  input: link":
        parser.error("expected macOS browser_tests link inputs")
    ninja = (out / "obj/chrome/test/browser_tests.ninja").read_text()
    flags = shlex.split(next(line for line in ninja.splitlines() if line.startswith("  ldflags =")))
    sdk = out / flags[flags.index("-isysroot") + 1]
    stubs = sorted(sdk.rglob("*.tbd"))
    if not stubs:
        parser.error(f"no SDK stubs in {sdk}")

    references = unresolved_objects(symbols(out, objects, "-A", "-P"))
    for files, options in [(libraries, []), (stubs, ["--arch=arm64", "--arch=arm64e"])]:
        for line in symbols(out, files, "-j", "--defined-only", *options):
            references.pop(line.strip(), None)
    missing = defaultdict(list)
    for name, owners in references.items():
        if name == b"___dso_handle" or name.startswith((b"_objc_msgSend$", b"section$start$", b"section$end$")):
            continue
        for owner in owners:
            archive, sep, member = owner.decode().partition("[")
            obj = str(Path(archive).parent / member[:-1]) if sep else archive
            missing[obj].append(name.decode())
    if missing:
        source = {}
        for line in query(out, sorted(missing)):
            if not line.startswith(" "):
                obj = line.removesuffix(":")
            elif line.startswith("    ../../") and obj not in source:
                source[obj] = line.strip().removeprefix("../../")
        for obj, names in sorted(missing.items()):
            for name in sorted(names):
                print(source.get(obj, obj), name, sep="\t")
    return bool(missing)


if __name__ == "__main__":
    raise SystemExit(main())
