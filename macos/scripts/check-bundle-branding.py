#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Verify the branded metadata and localized product strings in a built Ararat app."""

import argparse
from hashlib import sha256
from pathlib import Path
import plistlib
import re
import runpy
import subprocess
import sys

REPO = Path(__file__).resolve().parents[2]
HELPERS = (
    "", " (GPU)", " (Renderer)", " (Alerts)", " (Aperitif)",
    " (Aperitif GPU)", " (Aperitif Renderer)", " (Aperitif Alerts)",
)
PERMISSIONS = (
    "NSAudioCaptureUsageDescription",
    "NSBluetoothAlwaysUsageDescription",
    "NSBluetoothPeripheralUsageDescription",
    "NSCameraUsageDescription",
    "NSLocationUsageDescription",
    "NSMicrophoneUsageDescription",
    "NSWebBrowserPublicKeyCredentialUsageDescription",
)
LOCAL_NETWORK = "NSLocalNetworkUsageDescription"
PROJECT_CREDIT = r'<a\b[^>]*href="\$1"[^>]*>\s*Chromium\s*</a>'


def plist(path):
    return plistlib.loads(subprocess.check_output(["/usr/bin/plutil", "-convert", "xml1", "-o", "-", str(path)]))


def require(condition, description):
    if not condition:
        raise ValueError(description)


def check_icon(contents, info, expected_hash):
    require("CFBundleIconName" not in info and info.get("CFBundleIconFile") == "app.icns",
            f"{contents}: expected the bundled ICNS")
    require(sha256((contents / "Resources/app.icns").read_bytes()).digest() == expected_hash,
            f"{contents}: wrong application icon")


def check_metadata(app):
    contents = app / "Contents"
    info = plist(contents / "Info.plist")
    identifier = info.get("CFBundleIdentifier")
    require(identifier in ("net.iodine2.ararat", "net.iodine2.ararat.preview"), f"{app}: unknown channel")
    preview = identifier.endswith(".preview")
    product = "Ararat Preview" if preview else "Ararat"
    icon = REPO / "macos/Resources" / ("AppIconPreview.icns" if preview else "AppIcon.icns")
    expected_hash = sha256(icon.read_bytes()).digest()
    require(info.get("CFBundleName") == info.get("CFBundleDisplayName") == product, f"{app}: wrong product name")
    check_icon(contents, info, expected_hash)
    require("Ararat" in info.get(LOCAL_NETWORK, ""), f"{app}: wrong Local Network usage description")
    kinds = {item.get("UTTypeDescription") for item in info.get("UTExportedTypeDeclarations", [])}
    require({"Ararat Shortcut", "Ararat Extension"} <= kinds, f"{app}: wrong Finder file kinds")

    framework = contents / "Frameworks/Chromium Framework.framework/Versions/Current"
    for suffix in HELPERS:
        helper = framework / "Helpers" / f"Chromium Helper{suffix}.app" / "Contents"
        names = plist(helper / "Info.plist")
        expected_name = f"{product} Helper{suffix}"
        require(names.get("CFBundleName") == names.get("CFBundleDisplayName") == expected_name,
                f"{helper}: wrong helper name")
        require("Ararat" in names.get(LOCAL_NETWORK, ""), f"{helper}: wrong Local Network usage description")
        if suffix.endswith("Alerts)"):
            localized = plist(helper / "Resources/base.lproj/InfoPlist.strings")
            require(localized.get("CFBundleDisplayName") == product, f"{helper}: wrong localized name")
            check_icon(helper, names, expected_hash)

    localizations = sorted(contents.glob("Resources/*.lproj/InfoPlist.strings"))
    require({"en.lproj", "ja.lproj"} <= {file.parent.name for file in localizations},
            f"{app}: missing English or Japanese InfoPlist.strings")
    for localized_file in localizations:
        localized = plist(localized_file)
        for key in PERMISSIONS:
            require("Ararat" in localized.get(key, ""), f"{localized_file}: missing branded {key}")
        for key in (*PERMISSIONS, LOCAL_NETWORK, "Ararat Shortcut"):
            value = localized.get(key, "")
            require(value and "chromium" not in value.casefold(), f"{localized_file}: wrong {key}")
        require("Chromium Shortcut" not in localized, f"{localized_file}: obsolete Finder localization key")
    return framework / "Resources"


def check_locale_packs(resources, engine_out):
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(engine_out.parents[1] / "tools/grit"))
    from grit.format import data_pack

    messages = runpy.run_path(str(REPO / "engine/scripts/product-branding-strings.py"))["MESSAGES"]
    names = {name for parts in messages.values() for group in parts.values() for name in group}
    names.add("IDS_PREFERENCES_CORRUPT_ERROR")
    manifests = (
        "chrome/branded_strings_en-US.pak.info",
        "components/strings/components_branded_strings_en-US.pak.info",
        "components/strings/components_strings_en-US.pak.info",
    )
    resource_ids = {}
    for manifest in manifests:
        for line in (engine_out / "gen" / manifest).read_text().splitlines():
            name, resource_id, _ = line.split(",", maxsplit=2)
            if name in names:
                resource_ids[name] = int(resource_id)
    require(names == resource_ids.keys(), f"Missing GRIT resource IDs: {sorted(names - resource_ids.keys())}")

    for locale in ("en", "ja"):
        path = resources / f"{locale}.lproj/locale.pak"
        pack = data_pack.ReadDataPack(str(path))
        for name, resource_id in sorted(resource_ids.items()):
            value = pack.resources[resource_id].decode({data_pack.UTF8: "utf-8", data_pack.UTF16: "utf-16le"}[pack.encoding])
            if name == "IDS_VERSION_UI_LICENSE":
                value, credits = re.subn(PROJECT_CREDIT, "", value, count=1)
                require(credits == 1, f"{path}: missing upstream project link in {resource_id}")
            if name == "IDS_SAFETY_CHECK_EXTENSIONS_POLICY_VIOLATION":
                value = value.replace("Chrome Web Store" if locale == "en" else "Chrome ウェブストア", "")
            require(value and not re.search(r"\b(?:Chromium|Chrome)\b", value, re.IGNORECASE),
                    f"{path}: wrong product name in {name} ({resource_id})")
            if locale == "en" or name in ("IDS_SETTINGS_ABOUT_PROGRAM", "IDS_SHORT_PRODUCT_NAME"):
                require("ararat" in value.casefold(), f"{path}: missing product name in {name} ({resource_id})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("engine_out", type=Path)
    args = parser.parse_args()
    resources = check_metadata(args.app)
    check_locale_packs(resources, args.engine_out.resolve())
    print("Ararat bundle branding verified.")


if __name__ == "__main__":
    main()
