# /// script
# requires-python = ">=3.12"
# dependencies = ["vncdotool==1.4.2"]
# ///

import argparse
import base64
import io
import json
import os
from pathlib import Path
import shlex
import subprocess
import time
from urllib.parse import urlsplit

from PIL import Image
from vncdotool import api


LUME = "/Applications/lume.app/Contents/MacOS/lume"
VM = "ararat-test"
MARKER = """
ObjC.import('AppKit');
$.NSApplication.sharedApplication;
const frame = $.NSScreen.screens.firstObject.frame;
const marker = $.NSWindow.alloc.initWithContentRectStyleMaskBackingDefer(
    $.NSMakeRect(frame.origin.x + (frame.size.width - 64) / 2,
                 frame.origin.y + (frame.size.height - 64) / 2, 64, 64), 0, 2, false);
marker.level = $.NSFloatingWindowLevel;
marker.hasShadow = false;
marker.backgroundColor = $.NSColor.redColor;
marker.orderFrontRegardless;
$.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(5));
marker.backgroundColor = $.NSColor.blueColor;
$.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(5));
marker.orderOut(null);
"""


def marker_color(image):
    x, y = image.width // 2, image.height // 2
    center = image.crop((x - 4, y - 4, x + 4, y + 4))
    red, green, blue = center.convert("RGB").resize((1, 1)).getpixel((0, 0))
    if red > 180 and green < 80 and blue < 80:
        return "red"
    if blue > 180 and green < 80 and red < 80:
        return "blue"
    return None


def frames_advance(colors):
    colors = iter(colors)
    return "red" in colors and "blue" in colors


def vnc_colors(url, guest):
    while guest.poll() is None:
        with api.connect(f"127.0.0.1::{url.port}", password=url.password, timeout=4) as client:
            with io.BytesIO() as frame:
                client.captureScreen(frame, format="BMP")
                frame.seek(0)
                with Image.open(frame) as image:
                    yield marker_color(image)
        time.sleep(0.5)


def guest_command():
    scripts = Path(__file__).resolve().parent
    payloads = {
        "vm-run-in-console.sh": (scripts / "vm-run-in-console.sh").read_bytes(),
        "vm-local-network-setup.sh": (scripts / "vm-local-network-setup.sh").read_bytes(),
        "marker.js": MARKER.encode(),
    }
    stage = "\n".join(
        f"printf %s {shlex.quote(base64.b64encode(data).decode())} | /usr/bin/base64 -D > \"$scratch/{name}\""
        for name, data in payloads.items()
    )
    script = f"""
set -e -o pipefail
umask 077
console=$(/usr/sbin/scutil <<< 'show State:/Users/ConsoleUser')
if ! /usr/bin/awk '
  $1 == "Name" && $3 == "lume" {{ name = 1 }}
  $1 == "kCGSSessionOnConsoleKey" && $3 == "TRUE" {{ onconsole = 1 }}
  $1 == "kCGSessionLoginDoneKey" && $3 == "TRUE" {{ login = 1 }}
  END {{ exit !(name && onconsole && login) }}
' <<< "$console"; then
  echo 'Display preflight requires the logged-in lume console.' >&2
  exit 1
fi
scratch=$(mktemp -d /private/tmp/ararat-display-preflight.XXXXXX)
trap 'rm -rf -- "$scratch"' EXIT
{stage}
/bin/bash "$scratch/vm-local-network-setup.sh" --prepare-console
/bin/bash "$scratch/vm-run-in-console.sh" 15 /usr/bin/osascript -l JavaScript "$scratch/marker.js"
/bin/bash "$scratch/vm-local-network-setup.sh" --check-alerts
"""
    return f"/bin/bash -c {shlex.quote(script)}"


def check_display(env):
    vm_data = subprocess.check_output([LUME, "get", VM, "--format", "json"], env=env, timeout=10)
    (vm,) = json.loads(vm_data)
    url = urlsplit(vm["vncUrl"])
    if vm["name"] != VM or url.scheme != "vnc" or url.hostname != "127.0.0.1" or url.port is None:
        raise RuntimeError("ararat-test has no local VNC endpoint")
    boot = subprocess.check_output(
        [LUME, "ssh", VM, "--timeout", "10", "/usr/sbin/sysctl -n kern.boottime"], env=env, timeout=15
    )
    print(f"{VM} boot: {boot.decode().strip()}", flush=True)
    with subprocess.Popen([LUME, "ssh", VM, "--timeout", "25", guest_command()], env=env) as guest:
        colors = vnc_colors(url, guest)
        try:
            advanced = frames_advance(colors)
        except TimeoutError as error:
            raise RuntimeError("VNC stopped returning frames during the display check") from error
        finally:
            colors.close()
        if guest.wait() != 0:
            raise RuntimeError("ararat-test console or alert verification failed")
    if not advanced:
        raise RuntimeError("VNC display frames did not advance through the test colors")


def main():
    parser = argparse.ArgumentParser(description="Verify that ararat-test draws fresh VNC frames before running cases.")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("command", nargs=argparse.REMAINDER, help="Optional suite command following --")
    args = parser.parse_args()
    if args.self_test:
        red = marker_color(Image.new("RGB", (64, 64), "red"))
        blue = marker_color(Image.new("RGB", (64, 64), "blue"))
        black = marker_color(Image.new("RGB", (64, 64), "black"))
        assert (red, blue, black) == ("red", "blue", None)
        assert frames_advance([black, red, red, blue])
        assert not frames_advance([red, red, red])
        assert not frames_advance([blue, blue, red])
        print("Display preflight self-test passed.")
        return 0
    env = dict(os.environ, LUME_TELEMETRY_ENABLED="false")
    try:
        check_display(env)
    except (OSError, RuntimeError, ValueError, KeyError, subprocess.SubprocessError) as error:
        return parser.exit(1, f"Display preflight failed: {error}\n")
    print("Display preflight passed: VNC frames advanced.", flush=True)
    if args.command:
        command = args.command[1:] if args.command[0] == "--" else args.command
        if command:
            return subprocess.run(command, env=env).returncode
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
