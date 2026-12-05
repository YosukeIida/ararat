#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///

import argparse
import datetime
import hashlib
import http.server
import io
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import threading
import tomllib
import zipfile


EXTENSION_ID = "aapbdbdomjkkjkaonfhkkikfgjllcleb"
LISTING_URL = "https://chromewebstore.google.com/detail/google-translate/" + EXTENSION_ID
CRX_URL = "https://clients2.google.com/service/update2/crx"
FIXTURE = Path.home() / ".config/herdr-agent-team/ararat/data/webstore-fixture"
MAX_BYTES = 10 * 1024 * 1024
INSTALL_CONDITIONS = {"store_registry", "settings_row", "extensions_menu",
                      "profile_isolation", "pinned_url_tile", "permission_prompt_on_source_window"}
FIXTURE_CONDITIONS = {
    "cancel": {"permission_prompt_on_source_window", "cancelled"},
    "close": {"permission_prompt_on_source_window", "close_dismissed_without_install"},
    "policy": {"policy_refused"},
    "private": {"private_refused"},
    "offline": {"permission_prompt_on_source_window", "download_failed"},
    "invalid": {"permission_prompt_on_source_window", "download_failed"},
    "install": INSTALL_CONDITIONS | {"production_publisher_proof", "duplicate_refused"},
    "reopen": {"store_registry", "settings_row", "extensions_menu", "relaunch_kept_pin"},
}


def fetch(url, *args):
    return subprocess.check_output([
        "/usr/bin/curl", "-q", "--fail", "--silent", "--show-error", "--location",
        "--proto", "=https", "--proto-redir", "=https", "--noproxy", "*",
        "--max-filesize", str(MAX_BYTES), "--max-time", "30", *args, url,
    ])


def read_manifest(crx):
    if len(crx) > MAX_BYTES or not crx.startswith(b"Cr24\x03\x00\x00\x00"):
        raise ValueError("expected a bounded CRX3")
    with zipfile.ZipFile(io.BytesIO(crx)) as archive:
        if archive.getinfo("manifest.json").file_size > 64 * 1024:
            raise ValueError("unexpectedly large manifest")
        manifest = json.loads(archive.read("manifest.json"))
    if manifest.get("manifest_version") != 3 or not manifest.get("action"):
        raise ValueError("expected an MV3 extension with an action")
    return manifest


def record():
    if FIXTURE.exists():
        raise ValueError(f"fixture already exists at {FIXTURE}")
    inputs = Path(__file__).resolve().parents[2] / "engine/build-inputs.toml"
    product_version = tomllib.loads(inputs.read_text())["chromium_version"]
    listing = fetch(LISTING_URL)
    title = re.search(rb"<title>\s*([^<]+)</title>", listing)
    if not title or b"Google Translate" not in title[1]:
        raise ValueError("public Store listing did not identify Google Translate")
    crx = fetch(CRX_URL, "--get", "--data-urlencode", "response=redirect",
                "--data-urlencode", "os=mac", "--data-urlencode", "arch=arm64",
                "--data-urlencode", "prod=chromiumcrx",
                "--data-urlencode", f"prodversion={product_version}",
                "--data-urlencode", "acceptformat=crx3,puff",
                "--data-urlencode", f"x=id={EXTENSION_ID}&installsource=ondemand&uc")
    manifest = read_manifest(crx)
    metadata = {
        "id": EXTENSION_ID,
        "listing": LISTING_URL,
        "listing_title": title[1].decode("utf-8"),
        "name": "Google Translate",
        "version": manifest["version"],
        "recorded_utc": datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds"),
        "sha256": hashlib.sha256(crx).hexdigest(),
        "manifest": manifest,
    }
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".webstore-fixture.", dir=FIXTURE.parent) as directory:
        stage = Path(directory)
        (stage / "extension.crx").write_bytes(crx)
        (stage / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
        stage.rename(FIXTURE)
    print(json.dumps({key: value for key, value in metadata.items() if key != "manifest"}, indent=2))


def load_fixture(path):
    if (path / "metadata.json").stat().st_size > 128 * 1024 or (path / "extension.crx").stat().st_size > MAX_BYTES:
        raise ValueError("recorded fixture exceeds the expected size")
    metadata = json.loads((path / "metadata.json").read_text())
    crx = (path / "extension.crx").read_bytes()
    manifest = read_manifest(crx)
    if (metadata["id"] != EXTENSION_ID or metadata["version"] != manifest["version"]
            or metadata["manifest"] != manifest
            or metadata["sha256"] != hashlib.sha256(crx).hexdigest()):
        raise ValueError("recorded CRX and metadata do not match")
    return metadata, crx


def fixture_page(metadata, scenario):
    options = {
        "id": metadata["id"],
        "manifest": json.dumps(metadata["manifest"]),
        "localizedName": metadata["name"],
    }
    data = json.dumps({"options": options, "scenario": scenario}).replace("<", "\\u003c")
    return ("""<!doctype html><meta charset="utf-8"><title>ararat/ready</title><script>
const {options, scenario} = """ + data + """;
const report = name => { document.title = 'ararat/result/' + name; };
const error = () => chrome.runtime?.lastError?.message ?? '';
window.araratStart = () => {
  document.title = 'ararat/started';
  const store = chrome.webstorePrivate;
  if (!store) { report('api_missing'); return true; }
  if (scenario === 'private') {
    store.isInIncognitoMode(privateMode => {
      store.completeInstall(options.id, () => {
        report(privateMode && /guest\\/incognito/.test(error()) ? 'private_refused' : 'private_failed');
      });
    });
  } else if (scenario === 'policy') {
    store.getExtensionStatus(options.id, options.manifest, status => {
      store.completeInstall(options.id, () => {
        report(status === 'blocked_by_policy' && error() ? 'policy_refused' : 'policy_failed');
      });
    });
  } else {
    store.beginInstallWithManifest3(options, result => {
      const message = error();
      if (result === 'user_cancelled' || /cancelled install/i.test(message)) {
        report('cancelled');
      } else if (result === 'already_installed' || /already installed/i.test(message)) {
        report('already_installed');
      } else if (message || !['', 'success'].includes(result)) {
        report('begin_failed');
      } else {
        store.completeInstall(options.id, () => report(error() ? 'download_failed' : 'installed'));
      }
    });
  }
  return true;
};
</script>""").encode("utf-8")


class FixtureServer(http.server.ThreadingHTTPServer):
    def __init__(self, metadata, crx, scenario):
        super().__init__(("127.0.0.1", 0), FixtureHandler)
        self.page = fixture_page(metadata, scenario)
        self.crx = crx[:-1] + bytes([crx[-1] ^ 1]) if scenario == "invalid" else crx
        self.offline = scenario == "offline"
        self.download_count = 0
        self.download_lock = threading.Lock()


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/extension.crx":
            with self.server.download_lock:
                self.server.download_count += 1
            if self.server.offline:
                self.connection.shutdown(socket.SHUT_RDWR)
                return
            self.send_content(self.server.crx, "application/x-chrome-extension")
        elif self.path == "/":
            self.send_content(self.server.page, "text/html; charset=utf-8")
        else:
            self.send_error(404)

    def send_content(self, data, content_type):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_args):
        pass


def json_lines(data, prefix=""):
    for line in data.splitlines():
        if not line.startswith(prefix + "{"):
            continue
        try:
            yield json.loads(line[len(prefix):])
        except ValueError:
            continue


def run_browser(executable, scratch, mode, *flags):
    profile = scratch / "profile"
    profile.mkdir(exist_ok=True)
    env = dict(os.environ, TMPDIR=str(scratch.parent))
    result = subprocess.run([
        str(executable), f"--ararat-check={mode}", f"--user-data-dir={profile}",
        f"--ararat-db={scratch / 'workspace.sqlite'}", "--use-mock-keychain", *flags,
    ], env=env, capture_output=True, text=True, timeout=260 if mode == "webstore-live" else 55)
    check = next((entry for entry in reversed(list(json_lines(result.stdout)))
                  if entry.get("check") == mode), {})
    summary = {key: check[key] for key in ("webstore_phase", "conditions", "error") if key in check}
    print(json.dumps({"mode": mode, "exit": result.returncode, **summary}), flush=True)
    if result.returncode or check.get("ok") is not True:
        raise ValueError(f"{mode} did not pass")
    return result.stderr, summary["conditions"]


def run_fixture(executable, metadata, crx, scenario, scratch):
    if scenario == "policy":
        profile = scratch / "profile/Default"
        profile.mkdir(parents=True)
        prefs = {"extensions": {"install": {"denylist": [EXTENSION_ID]}}}
        (profile / "Preferences").write_text(json.dumps(prefs))
    if scenario == "install":
        (scratch / "extension.crx").write_bytes(crx)
    with FixtureServer(metadata, crx, scenario) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        url = f"http://127.0.0.1:{server.server_port}/"
        try:
            _, conditions = run_browser(
                executable, scratch, "webstore-fixture", "--disable-background-networking",
                "--ararat-webstore-case=" + scenario, "--apps-gallery-url=" + url,
                "--apps-gallery-download-url=" + url + "extension.crx",
                "--apps-gallery-update-url=" + url + "extension.crx",
            )
        finally:
            server.shutdown()
            thread.join()
        if scenario == "install":
            if server.download_count != 1:
                raise ValueError(f"install and repeat used {server.download_count} CRX downloads")
        elif bool(server.download_count) != (scenario in {"offline", "invalid"}):
            raise ValueError(f"unexpected CRX download behavior in {scenario}")
        require_conditions(conditions, FIXTURE_CONDITIONS[scenario])
        print(json.dumps({"case": scenario, "crx_downloads": server.download_count,
                          "conditions": conditions}), flush=True)


def require_conditions(conditions, expected):
    missing = sorted(field for field in expected if conditions.get(field) is not True)
    if missing:
        raise ValueError("required browser checks missing: " + ", ".join(missing))


def run_checks(executable, operation, fixture_path):
    temp = Path(tempfile.gettempdir()).resolve()
    if operation == "live":
        print("In Ararat, click the Store listing's Add button. The check accepts the visible permission prompt.", flush=True)
        with tempfile.TemporaryDirectory(prefix="ararat-webstore.", dir=temp) as directory:
            stderr, conditions = run_browser(executable, Path(directory), "webstore-live")
        require_conditions(conditions, INSTALL_CONDITIONS | {"update_check_finished"})
        updates = list(json_lines(stderr, "ararat-webstore-update "))
        if not updates:
            raise ValueError("no extension update POST observed")
        for update in updates:
            if (update["cookie_header"] or not update["credentials_omitted"]
                    or not {"appid", "version", "updatecheck"} <= set(update["app_fields"])):
                raise ValueError("unexpected extension update request")
            print(json.dumps({"update": update}), flush=True)
        return
    metadata, crx = load_fixture(fixture_path)
    for scenario in ("cancel", "close", "policy", "private", "offline", "invalid", "install"):
        with tempfile.TemporaryDirectory(prefix="ararat-webstore.", dir=temp) as directory:
            scratch = Path(directory)
            try:
                run_fixture(executable, metadata, crx, scenario, scratch)
                if scenario == "install":
                    run_fixture(executable, metadata, crx, "reopen", scratch)
            except ValueError as error:
                raise ValueError(f"{scenario}: {error}") from error


def main():
    parser = argparse.ArgumentParser(description="Record or check the Chrome Web Store installation flow")
    commands = parser.add_subparsers(dest="operation", required=True)
    commands.add_parser("record")
    for operation in ("live", "fixture"):
        command = commands.add_parser(operation)
        command.add_argument("app", type=Path, help="path to the staged Ararat.app")
        if operation == "fixture":
            command.add_argument("--fixture-dir", type=Path, default=FIXTURE)
    args = parser.parse_args()
    try:
        if args.operation == "record":
            record()
        else:
            executable = args.app.resolve() / "Contents/MacOS/Ararat"
            if not executable.is_file() or not os.access(executable, os.X_OK):
                raise ValueError("expected an Ararat.app bundle")
            run_checks(executable, args.operation, getattr(args, "fixture_dir", FIXTURE))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
