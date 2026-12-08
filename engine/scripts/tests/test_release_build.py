#!/usr/bin/env python3
"""Tests for the default engine build on a miniature macOS checkout."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


ENGINE = Path(__file__).resolve().parents[2]
APP = Path("Chromium.app/Contents/MacOS/Chromium")


def write_tool(path, body):
    path.write_text("#!/bin/sh\nset -eu\n" + body)
    path.chmod(0o755)


def snapshot(directory):
    entries = {}
    for path in [directory, *directory.rglob("*")]:
        stat = path.stat()
        entries[path.relative_to(directory)] = (
            stat.st_mode, stat.st_mtime_ns, path.read_bytes() if path.is_file() else None
        )
    return entries


class ReleaseBuild(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name).resolve()
        engine = root / "repo/engine"
        self.scripts = engine / "scripts"
        src = root / "checkout/src"
        self.out = src / "out"
        self.build_root = root / "build"
        tools = self.build_root / "depot_tools"
        for directory in (
            self.scripts, engine / "ararat", engine / "patches/ararat",
            src / "ararat/core", src / "chrome", tools, root / "home", root / "tmp",
        ):
            directory.mkdir(parents=True)
        self.env = {
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "HOME": str(root / "home"),
            "TMPDIR": str(root / "tmp"),
            "ARARAT_BUILD_ROOT": str(self.build_root),
            "ARARAT_SRC_DIR": str(src),
        }
        for name in ("build", "env.sh", "gen", "series-check"):
            shutil.copy2(ENGINE / "scripts" / name, self.scripts / name)
        for name in ("args.gn", "build-inputs.toml"):
            shutil.copy2(ENGINE / name, engine / name)
        (engine / "patches/series").touch()
        (engine / "patches/ararat/link-ararat-layer.patch").touch()
        (engine / "ararat/ararat.exports").touch()
        (src / "ararat/core/ararat.exports").touch()
        (src / "BUILD.gn").touch()
        (src / "chrome/VERSION").write_text("MAJOR=1\nMINOR=2\nBUILD=3\nPATCH=4\n")
        self.invoke("git", "init", "-q", src)
        self.invoke("/bin/bash", "-euc", '. "$1"; manifest_record', "bash", self.scripts / "env.sh")

        write_tool(tools / "sysctl", '[ "$*" = "-n hw.ncpu" ]\necho 8\n')
        write_tool(tools / "gn", """\
[ "$1" = gen ]
awk -F= '
    {sub(/#.*/, ""); gsub(/[[:space:]]/, "")}
    $1 == "is_official_build" {official=$2}
    $1 == "is_debug" {debug=$2}
    END {print (official == "true" && debug == "false") ? "release" : "development"}
' "$2/args.gn" > "$2/build.ninja"
""")
        write_tool(tools / "autoninja", """\
if [ "$1" = ninja ]; then shift; fi
[ "$1" = -C ]
cd "$2"
[ "$3" = chrome ]
if [ -f "$ARARAT_BUILD_ROOT/fail-build" ]; then
    touch "$ARARAT_BUILD_ROOT/build-failed"
    exit 23
fi
app=Chromium.app/Contents/MacOS/Chromium
framework='obj/chrome/chrome_framework_shared_library/Chromium Framework'
mkdir -p "$(dirname "$app")" "$(dirname "$framework")"
kind=$(cat build.ninja)
printf '#!/bin/sh\\necho %s\\n' "$kind" > "$app"
chmod +x "$app"
echo 'void AraratMain(void) {}' | /usr/bin/cc -x c -c -o "$framework" -
""")
        for name in ("ninja", "siso"):
            (tools / name).symlink_to("autoninja")
        self.invoke(self.scripts / "gen")

    def invoke(self, *args, check=True):
        result = subprocess.run(
            args, cwd=self.build_root, env=self.env, timeout=30, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        if check:
            self.assertEqual(result.returncode, 0, result.stdout)
        return result

    def test_default_build_only_updates_out_ararat(self):
        self.invoke(self.scripts / "gen", "--dev")
        shutil.copytree(self.out / "Ararat", self.out / "AraratRelease")
        before = {}
        for name in ("Dev", "AraratRelease"):
            directory = self.out / name
            app = directory / APP
            app.parent.mkdir(parents=True)
            write_tool(app, f"echo 'previous {directory.name} build'\n")
            before[directory] = snapshot(directory)

        self.invoke(self.scripts / "build")

        app = self.out / "Ararat" / APP
        self.assertTrue(app.is_file(), "no engine built under out/Ararat")
        self.assertEqual(self.invoke(app).stdout.strip(), "release")
        for directory, expected in before.items():
            with self.subTest(directory=directory.name):
                self.assertEqual(snapshot(directory), expected)

    def test_failed_rebuild_exits_nonzero(self):
        self.invoke(self.scripts / "build")
        (self.build_root / "fail-build").touch()
        result = self.invoke(self.scripts / "build", check=False)
        self.assertTrue((self.build_root / "build-failed").is_file(), result.stdout)
        self.assertNotEqual(result.returncode, 0, "failed build reported success")


if __name__ == "__main__":
    unittest.main(verbosity=2)
