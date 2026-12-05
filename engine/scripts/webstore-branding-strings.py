#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Emit the Web Store resource patch from an unpatched Chromium source tree."""

import argparse
from difflib import unified_diff
from io import StringIO
from pathlib import Path
import re
import sys
from xml.etree import ElementTree

MESSAGES = {
    "IDS_EXTENSION_INSTALLED_HEADING": "$2",
    "IDS_EXTENSION_INSTALLED_PROMO_EXPLICIT_SIGNIN_MESSAGE": "$1",
}
PRODUCT = '<ph name="PRODUCT_NAME" />'
LOCALIZED_BRANDS = {
    ("chromium", "hi"): ("Chromium|क्रोमियम", PRODUCT),
    ("google_chrome", "cs"): ("Chromu", f"prohlížeče {PRODUCT}"),
    ("google_chrome", "sk"): ("Chromu", f"prehliadača {PRODUCT}"),
}


def replace_once(text, pattern, replacement, label):
    updated, count = re.subn(pattern, replacement, text)
    if count != 1:
        raise ValueError(f"{label}: expected one match for {pattern!r}, got {count}")
    return updated


def emit_diff(source, path, before, after):
    relative = path.relative_to(source)
    sys.stdout.writelines(
        unified_diff(before.splitlines(keepends=True), after.splitlines(keepends=True),
                     fromfile=f"a/{relative}", tofile=f"b/{relative}")
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("chromium_src", type=Path)
    source = parser.parse_args().chromium_src.resolve()
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(source / "tools/grit"))
    from grit import grd_reader

    for brand, label, default_pattern in (
        ("chromium", "Chromium", "Chromium"),
        ("google_chrome", "Chrome", r"(?:Google )?Chrome"),
    ):
        grd = source / "chrome/app" / f"{brand}_strings.grd"
        before = grd.read_text(encoding="utf-8")
        after = before
        for name, argument in MESSAGES.items():
            pattern = rf'(<message name="{name}"[^>]*>(?:(?!</message>).)*?){label}(\s*</message>)'
            placeholder = f'<ph name="PRODUCT_NAME">{argument}<ex>{label}</ex></ph>'
            after = replace_once(after, re.compile(pattern, re.DOTALL),
                                 rf"\g<1>{placeholder}\g<2>", grd)

        old_tree = grd_reader.Parse(StringIO(before), dir=str(grd.parent),
                                    skip_validation_checks=True)
        new_tree = grd_reader.Parse(StringIO(after), dir=str(grd.parent),
                                    skip_validation_checks=True)
        fingerprints = {
            name: (old_tree.GetNodeById(name).clique.GetId(),
                   new_tree.GetNodeById(name).clique.GetId())
            for name in MESSAGES
        }
        emit_diff(source, grd, before, after)

        for entry in ElementTree.fromstring(before).findall("translations/file"):
            language = entry.attrib["lang"]
            path = grd.parent / entry.attrib["path"]
            before_xtb = path.read_text(encoding="utf-8")
            after_xtb = before_xtb
            for name, (old_id, new_id) in fingerprints.items():
                if f'id="{new_id}"' in before_xtb:
                    raise ValueError(f"{path}: {name} already has fingerprint {new_id}")
                brand_pattern, replacement = LOCALIZED_BRANDS.get(
                    (brand, language), (default_pattern, PRODUCT))
                if (brand, language, name) == ("google_chrome", "ru", "IDS_EXTENSION_INSTALLED_HEADING"):
                    brand_pattern, replacement = "установлено", f"установлено в браузере {PRODUCT}"

                def translate(match):
                    text = replace_once(match[1], brand_pattern, replacement, f"{path}: {name}")
                    return f'<translation id="{new_id}">{text}</translation>'

                after_xtb = replace_once(after_xtb, rf'<translation id="{old_id}">(.*?)</translation>',
                                         translate, path)
            emit_diff(source, path, before_xtb, after_xtb)


if __name__ == "__main__":
    main()
