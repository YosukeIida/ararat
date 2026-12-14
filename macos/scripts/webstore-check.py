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
import socketserver
import subprocess
import tempfile
import threading
import tomllib
from urllib.parse import urlsplit
import zipfile


EXTENSION_ID = "aapbdbdomjkkjkaonfhkkikfgjllcleb"
LISTING_URL = "https://chromewebstore.google.com/detail/google-translate/" + EXTENSION_ID
CRX_URL = "https://clients2.google.com/service/update2/crx"
FIXTURE = Path.home() / ".config/herdr-agent-team/ararat/data/webstore-fixture"
MAX_BYTES = 10 * 1024 * 1024
INSTALL_CONDITIONS = {"store_registry", "settings_row", "extensions_menu",
                      "profile_isolation", "pinned_url_tile", "permission_prompt_on_source_window",
                      "no_stock_browser", "observed_idle"}
FIXTURE_CONDITIONS = {
    "cancel": {"permission_prompt_on_source_window", "cancelled"},
    "close": {"permission_prompt_on_source_window", "close_dismissed_without_install"},
    "policy": {"policy_refused", "policy_dialog_on_source_window"},
    "private": {"private_refused", "private_no_prompt"},
    "interrupted": {"permission_prompt_on_source_window", "download_failed"},
    "invalid": {"permission_prompt_on_source_window", "download_failed"},
    "install": INSTALL_CONDITIONS | {"production_publisher_proof", "duplicate_and_retry_refused",
                                     "post_install_on_source_window", "post_install_text", "settings_close_cancelled", "other_profile_cancelled",
                                     "other_profile_installed_once"},
    "reopen": {"store_registry", "settings_row", "extensions_menu", "relaunch_kept_pin",
               "observed_idle", "update_check_finished"},
    "corrupt": {"corrupt_disabled"},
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
let started = false;
let duplicateRefused = false;
window.araratStart = () => {
  const store = chrome.webstorePrivate;
  if (!store) { report('api_missing'); return true; }
  if (started) {
    store.beginInstallWithManifest3(options, result => {
      const message = error();
      duplicateRefused = result === 'already_installed' || message === 'This item is already installed';
      if (duplicateRefused) document.title = 'ararat/duplicate/refused';
      else report('duplicate_begin_not_refused');
    });
    return true;
  }
  started = true;
  document.title = 'ararat/started';
  if (scenario === 'private') {
    store.isInIncognitoMode(privateMode => {
      store.beginInstallWithManifest3(options, () => {
        report(privateMode && error() === 'Apps cannot be installed in guest/incognito mode'
          ? 'private_refused' : 'private_failed');
      });
    });
  } else if (scenario === 'policy') {
    store.beginInstallWithManifest3(options, result => {
      const message = error();
      report(result === 'blocked_by_policy' && message === 'Extension installation is blocked by policy'
        ? 'policy_refused' : 'policy_failed');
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
        store.completeInstall(options.id, () => {
          if (error()) { report('download_failed'); return; }
          if (scenario !== 'install') { report('unexpected_install'); return; }
          store.completeInstall(options.id, () => {
            report(duplicateRefused && error().endsWith('does not match a previous call to beginInstallWithManifest3')
              ? 'duplicate_and_retry_refused' : 'duplicate_completion_not_refused');
          });
        });
      }
    });
  }
  return true;
};
</script>""").encode("utf-8")


def item_snippet(metadata):
    # FetchItemSnippetResponse from Chromium's extensions/browser/cws_item_service.proto.
    fields = {1: metadata["id"], 2: json.dumps(metadata["manifest"]),
              3: metadata["name"], 5: "/item-icon.png"}
    encoded = bytearray()
    for field, value in fields.items():
        data = value.encode()
        encoded.append((field << 3) | 2)
        size = len(data)
        while size >= 128:
            encoded.append((size & 127) | 128)
            size >>= 7
        encoded.append(size)
        encoded.extend(data)
    return bytes(encoded)


class FixtureServer(http.server.ThreadingHTTPServer):
    def __init__(self, metadata, crx, scenario):
        super().__init__(("127.0.0.1", 0), FixtureHandler)
        self.page = fixture_page(metadata, scenario)
        self.snippet = item_snippet(metadata) if scenario == "install" else None
        if self.snippet is not None:
            with zipfile.ZipFile(io.BytesIO(crx)) as archive:
                icon = archive.getinfo(metadata["manifest"]["icons"]["16"])
                if icon.file_size > 64 * 1024:
                    raise ValueError("unexpectedly large fixture icon")
                self.icon = archive.read(icon)
        self.crx = crx[:-1] + bytes([crx[-1] ^ 1]) if scenario == "invalid" else crx
        self.interrupted = scenario == "interrupted"
        self.update_app = {"appid": EXTENSION_ID, "status": "error-unknownApplication"}
        if scenario != "reopen":
            self.update_app.update(status="ok", updatecheck={"status": "noupdate"})
        self.download_count = 0
        self.update_count = 0
        self.snippet_count = 0
        self.download_lock = threading.Lock()

    def server_bind(self):
        # HTTPServer.server_bind reverse-resolves the address to populate server_name.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address
        if self.server_name != "127.0.0.1":
            raise ValueError("Web Store fixture must bind to 127.0.0.1")


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        parsed = urlsplit(self.path)
        if parsed.path == "/extension.crx":
            with self.server.download_lock:
                if parsed.query:
                    self.server.update_count += 1
                else:
                    self.server.download_count += 1
            if parsed.query:
                self.send_error(404)
            else:
                self.send_content(self.server.crx, "application/x-chrome-extension",
                                  truncate=self.server.interrupted)
        elif self.path == "/":
            self.send_content(self.server.page, "text/html; charset=utf-8")
        elif self.path == "/item-icon.png" and self.server.snippet is not None:
            self.send_content(self.server.icon, "image/png")
        else:
            self.send_error(404)

    def do_POST(self):
        if self.path == "/item/" + EXTENSION_ID and self.server.snippet is not None:
            length = self.headers.get("Content-Length", "")
            if not length.isascii() or not length.isdecimal() or len(length) > 4:
                self.send_error(400)
                return
            self.rfile.read(int(length))
            with self.server.download_lock:
                self.server.snippet_count += 1
            self.send_content(self.server.snippet, "application/x-protobuf")
            return
        if self.path != "/extension.crx":
            self.send_error(404)
            return
        with self.server.download_lock:
            self.server.update_count += 1
        try:
            size = int(self.headers.get("Content-Length", 0))
            if not 0 < size <= MAX_BYTES:
                raise ValueError("unexpected update request")
            request = json.loads(self.rfile.read(size))["request"]
            app, = request["apps"]
            if app["appid"] != EXTENSION_ID or "updatecheck" not in app:
                raise ValueError("unexpected app in update request")
        except (ValueError, KeyError, TypeError):
            self.send_error(400)
            return
        response = {"response": {"protocol": request["protocol"], "apps": [self.server.update_app]}}
        self.send_content(b")]}'" + json.dumps(response).encode(), "application/json")

    def send_content(self, data, content_type, *, truncate=False):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if truncate:
            self.wfile.write(data[:len(data) // 2])
            self.connection.shutdown(socket.SHUT_WR)
        else:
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
    try:
        result = subprocess.run([
            str(executable), f"--ararat-check={mode}", f"--user-data-dir={profile}",
            f"--ararat-db={scratch / 'workspace.sqlite'}", "--use-mock-keychain", *flags,
        ], env=env, capture_output=True, text=True, timeout=260 if mode == "webstore-live" else 55)
    except subprocess.TimeoutExpired as error:
        output = (error.stdout or b"").decode(errors="replace")
        stderr = (error.stderr or b"").decode(errors="replace")
        report_browser(mode, output, stderr, "timeout")
        raise
    check = report_browser(mode, result.stdout, result.stderr, result.returncode)
    if result.returncode or check.get("ok") is not True:
        raise ValueError(f"{mode} did not pass")
    return result.stderr, check["conditions"]


def report_browser(mode, stdout, stderr, status):
    for entry in json_lines(stderr, "ararat-webstore-trace "):
        print(json.dumps({"webstore_trace": entry}), flush=True)
    check = next((entry for entry in reversed(list(json_lines(stdout)))
                  if entry.get("check") == mode), {})
    summary = {key: check[key] for key in ("webstore_phase", "conditions", "error",
                                         "post_install_dialog", "policy_dialog",
                                         "webstore_snapshot") if key in check}
    print(json.dumps({"mode": mode, "exit": status, **summary}), flush=True)
    return check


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
        url = f"http://{server.server_name}:{server.server_port}/"
        try:
            stderr, conditions = run_browser(
                executable, scratch, "webstore-fixture", "--disable-background-networking",
                "--ararat-webstore-case=" + scenario, "--apps-gallery-url=" + url,
                "--apps-gallery-download-url=" + url + "extension.crx",
                "--apps-gallery-update-url=" + url + "extension.crx",
            )
        finally:
            server.shutdown()
            thread.join()
            with server.download_lock:
                print(json.dumps({"case": scenario, "crx_downloads": server.download_count,
                                  "item_requests": server.snippet_count,
                                  "update_requests": server.update_count}), flush=True)
        if scenario == "install":
            if server.download_count != 2 or server.snippet_count != 3:
                raise ValueError(f"expected two profile installs and three Settings attempts, got "
                                 f"{server.download_count} CRX downloads and {server.snippet_count} item requests")
        elif bool(server.download_count) != (scenario in {"interrupted", "invalid"}):
            raise ValueError(f"unexpected CRX download behavior in {scenario}")
        expected_updates = int(scenario == "reopen")
        if server.update_count != expected_updates:
            raise ValueError(f"expected {expected_updates} update requests, got {server.update_count}")
        check_update_requests(stderr, scenario == "reopen")
        require_conditions(conditions, FIXTURE_CONDITIONS[scenario] | {"automatic_updates_disabled"})


def check_update_requests(stderr, pressed):
    before, marker, after = stderr.partition("ararat-webstore-manual-check\n")
    prefix = "ararat-webstore-update "
    updates = list(json_lines(after, prefix))
    if (list(json_lines(before, prefix)) or bool(marker) != pressed
            or "ararat-webstore-manual-check\n" in after or len(updates) != int(pressed)):
        raise ValueError("expected one update POST after the button and none before it" if pressed
                         else "an extension update ran without the button")
    for update in updates:
        if (not update["credentials_omitted"]
                or not {"appid", "version", "updatecheck"} <= set(update["app_fields"])):
            raise ValueError("unexpected extension update request")
        print(json.dumps({"update": update}), flush=True)


def corrupt_worker(scratch, metadata):
    worker = Path(metadata["manifest"]["background"]["service_worker"])
    version = metadata["version"]
    if worker.is_absolute() or ".." in worker.parts or not re.fullmatch(r"[0-9]+(?:\.[0-9]+){0,3}", version):
        raise ValueError("invalid fixture worker path or version")
    root = scratch / "profile/Default/Extensions" / EXTENSION_ID
    candidates = list(root.glob(version + "_*/" + worker.as_posix()))
    if len(candidates) != 1 or candidates[0].resolve() != candidates[0] or not candidates[0].is_file():
        raise ValueError("expected one installed service worker inside the scratch profile")
    with candidates[0].open("r+b") as file:
        b = file.read(1)
        if not b:
            raise ValueError("installed service worker is empty")
        file.seek(0)
        file.write(bytes([b[0] ^ 1]))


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
        require_conditions(conditions, INSTALL_CONDITIONS | {"update_check_finished", "automatic_updates_disabled"})
        check_update_requests(stderr, True)
        return
    metadata, crx = load_fixture(fixture_path)
    for scenario in ("cancel", "close", "policy", "private", "interrupted", "invalid", "install"):
        with tempfile.TemporaryDirectory(prefix="ararat-webstore.", dir=temp) as directory:
            scratch = Path(directory)
            try:
                run_fixture(executable, metadata, crx, scenario, scratch)
                if scenario == "install":
                    run_fixture(executable, metadata, crx, "reopen", scratch)
                    corrupt_worker(scratch, metadata)
                    run_fixture(executable, metadata, crx, "corrupt", scratch)
            except (ValueError, subprocess.TimeoutExpired) as error:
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
