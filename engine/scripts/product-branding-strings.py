#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Emit the product branding patch from the Chromium tree before it is applied."""

import argparse
from difflib import unified_diff
from io import StringIO
from pathlib import Path
import re
import sys
from xml.etree import ElementTree

MESSAGES = {
    "chrome/app/chromium_strings.grd": {
        "chromium_strings.grd": (
            "IDS_SHORT_PRODUCT_NAME",
            "IDS_COULDNT_STARTUP_PROFILE_ERROR",
            "IDS_CANT_WRITE_USER_DIRECTORY_SUMMARY",
            "IDS_PROFILE_TOO_NEW_ERROR",
            "IDS_PREFERENCES_CORRUPT_ERROR",
            "IDS_PROFILE_IN_USE_POSIX",
            "IDS_BROWSER_WINDOW_TITLE_FORMAT",
            "IDS_ACCESSIBLE_BROWSER_WINDOW_TITLE_FORMAT",
            "IDS_ACCNAME_APP",
            "IDS_HELPER_NAME",
            "IDS_SHORT_HELPER_NAME",
            "IDS_MEDIA_STREAM_STATUS_TRAY_TEXT_AUDIO_AND_VIDEO",
            "IDS_MEDIA_STREAM_STATUS_TRAY_TEXT_AUDIO_ONLY",
            "IDS_MEDIA_STREAM_STATUS_TRAY_TEXT_VIDEO_ONLY",
            "IDS_WEBHID_SYSTEM_TRAY_ICON_TITLE",
            "IDS_WEBUSB_SYSTEM_TRAY_ICON_TITLE",
            "IDS_SEARCHBOX_PICKER_HEADLINE",
            "IDS_DESKTOP_MEDIA_PICKER_SOURCE_TYPE_TAB",
            "IDS_DESKTOP_MEDIA_PICKER_TITLE_WEB_CONTENTS_ONLY",
            "IDS_DESKTOP_MEDIA_PICKER_SCREEN_PERMISSION_TEXT_MAC",
            "IDS_DESKTOP_MEDIA_PICKER_SCREEN_PERMISSION_TEXT_PERIOD_MAC",
            "IDS_DESKTOP_MEDIA_PICKER_WINDOW_PERMISSION_TEXT_MAC",
            "IDS_DESKTOP_MEDIA_PICKER_WINDOW_PERMISSION_TEXT_PERIOD_MAC",
            "IDS_DESKTOP_MEDIA_PICKER_PERMISSION_RESTART_TEXT_MAC",
            "IDS_DESKTOP_MEDIA_PICKER_SYSTEM_AUDIO_PERMISSION_TEXT_MAC",
            "IDS_SERIAL_DEVICE_CHOOSER_AUTHORIZE_BLUETOOTH",
            "IDS_DOWNLOAD_BUBBLE_SUBPAGE_SUMMARY_UNKNOWN_SOURCE",
            "IDS_DOWNLOAD_BUBBLE_SUBPAGE_SUMMARY_WARNING_BLOCKED_LEARN_MORE_LINK",
            "IDS_DOWNLOAD_BUBBLE_SUBPAGE_SUMMARY_DEEP_SCANNING_PROMPT_LOCAL_DECRYPTION",
            "IDS_PROMPT_DOWNLOAD_CHANGES_SETTINGS",
            "IDS_PROMPT_MALICIOUS_DOWNLOAD_URL",
            "IDS_PROMPT_MALICIOUS_DOWNLOAD_CONTENT",
            "IDS_BLOCK_REASON_PROMPT_FOR_SCANNING",
            "IDS_BLOCK_DOWNLOAD_REASON_DANGEROUS",
            "IDS_BLOCK_DOWNLOAD_REASON_DANGEROUS_COOKIE_THEFT",
            "IDS_BLOCK_DOWNLOAD_REASON_UNCOMMON",
            "IDS_BLOCK_DOWNLOAD_REASON_UNCOMMON_SUSPICIOUS_ARCHIVE",
            "IDS_BLOCK_DOWNLOAD_REASON_POTENTIALLY_UNWANTED",
            "IDS_DOWNLOAD_WARNING_BYPASS_PROMPT_LEARN_MORE_LINK",
            "IDS_DOWNLOAD_WARNING_BYPASS_PROMPT_LEARN_MORE_LINK_ACCESSIBLE",
            "IDS_EXTENSION_UNINSTALL_PROMPT_REMOVE_DATA_CHECKBOX",
            "IDS_EXTENSION_ALERT_ITEM_BLOCKLISTED_MALWARE",
            "IDS_EXTENSIONS_ALERT_ITEM_BLOCKLISTED_MALWARE_TITLE",
            "IDS_EXTENSIONS_MV2_DEPRECATION_MESSAGE_DISABLED_SUBTITLE",
            "IDS_EXTENSIONS_MV2_DEPRECATION_PANEL_DISABLED_SUBTITLE",
            "IDS_EXTENSIONS_MV2_DEPRECATION_PANEL_REMOVE_BUTTON_ACC_LABEL",
            "IDS_SAFETY_CHECK_EXTENSIONS_MALWARE",
            "IDS_SAFETY_CHECK_EXTENSIONS_POLICY_VIOLATION",
            "IDS_SAFETY_CHECK_EXTENSIONS_UNPUBLISHED",
            "IDS_EXTENSIONS_SC_DESCRIPTION",
            "IDS_EXTENSIONS_MULTIPLE_UNSUPPORTED_DISABLED_BODY",
            "IDS_EXTENSIONS_SINGLE_UNSUPPORTED_DISABLED_BODY",
            "IDS_EXTENSIONS_SAFETY_CHECK_PRIMARY_LABEL",
            "IDS_EXTENSIONS_SAFETY_CHECK_OFFSTORE",
            "IDS_EXTENSIONS_SAFETY_CHECK_OFFSTORE_ON",
            "IDS_EXTENSIONS_SAFETY_CHECK_OFFSTORE_OFF",
            "IDS_EXTENSIONS_SAFETY_CHECK_NO_PRIVACY_PRACTICES",
            "IDS_EXTENSIONS_ITEM_SHOW_ACCESS_REQUESTS_IN_TOOLBAR",
            "IDS_EXTENSIONS_ISOLATED_MODE_WARNING",
            "IDS_PENDING_CHANGE_WARNING",
            "IDS_RUNTIME_PERMISSION_OS_REASON_TEXT",
            "IDS_CHROMIUM_SHORCUT_DESCRIPTION",
            "IDS_EXTENSIONS_INCOGNITO_WARNING",
            "IDS_DOWNLOAD_STATUS_CRX_INSTALL_RUNNING",
            "IDS_ABANDON_DOWNLOAD_DIALOG_BROWSER_MESSAGE",
            "IDS_HISTORY_HISTORY_MENU_ITEM",
            "IDS_PDF_INFOBAR_TEXT",
            "IDS_BLOCK_DOWNLOAD_REASON_DANGEROUS_FILETYPE",
            "IDS_BLOCK_DOWNLOAD_REASON_INSECURE",
            "IDS_BLOCK_DOWNLOAD_REASON_UNVERIFIED_NO_SAFE_BROWSING",
            "IDS_CREATE_SHORTCUT_NOT_APPS_DIALOG_SUBTITLE",
            "IDS_EXTENSIONS_MENU_ZERO_STATE_DESC",
            "IDS_EXTENSIONS_SHORTCUT_SCOPE_IN_CHROME",
            "IDS_EXTENSIONS_UNINSTALL",
            "IDS_PASSWORDS_AUTHENTICATION_PROMPT_PREFIX",
            "IDS_PASSWORD_MANAGER_EXPORT_DIALOG_TITLE",
            "IDS_PASSWORD_MANAGER_IMPORT_DIALOG_TITLE",
            "IDS_PASSWORD_MANAGER_TITLE_BRAND",
        ),
        "settings_chromium_strings.grdp": (
            "IDS_SETTINGS_ABOUT_PROGRAM",
            "IDS_SETTINGS_SITE_DATA_PAGE_CLEAR_ON_EXIT_WITH_EXCEPTION_RADIO_SUBLABEL",
            "IDS_SETTINGS_SITE_DATA_PAGE_DELETE_ON_EXIT_EXCEPTIONS_SUB_HEADING",
            "IDS_SETTINGS_SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_SETTING_SUBLABEL",
            "IDS_SETTINGS_SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_AND_NOTIFICATIONS_SETTING_SUBLABEL",
            "IDS_SETTINGS_SITE_SETTINGS_PDFS_BLOCKED",
            "IDS_SETTINGS_SITE_SITE_DETAILS_CAMERA_BLOCKED_BY_OS",
            "IDS_SETTINGS_SITE_SITE_DETAILS_MICROPHONE_BLOCKED_BY_OS",
            "IDS_SETTINGS_SITE_SITE_DETAILS_LOCATION_BLOCKED_BY_OS",
            "IDS_SETTINGS_SITE_SETTINGS_CAMERA_BLOCKED_BY_OS",
            "IDS_SETTINGS_SITE_SETTINGS_LOCATION_BLOCKED_BY_OS",
            "IDS_SETTINGS_SITE_SETTINGS_MIC_BLOCKED_BY_OS",
            "IDS_SETTINGS_DEFAULT_BROWSER_DEFAULT",
            "IDS_SETTINGS_DEFAULT_BROWSER_ERROR",
            "IDS_SETTINGS_DEFAULT_BROWSER_MAKE_DEFAULT",
            "IDS_SETTINGS_HTTPS_FIRST_MODE_DISABLED_SUBLABEL",
            "IDS_SETTINGS_HTTPS_FIRST_MODE_ENABLED_FULL_SUBLABEL",
            "IDS_SETTINGS_HTTPS_FIRST_MODE_ENABLED_INCOGNITO_SUBLABEL",
            "IDS_SETTINGS_HTTPS_FIRST_MODE_SUBTITLE",
            "IDS_SETTINGS_PERFORMANCE_BATTERY_SAVER_MODE_SETTING_DESCRIPTION",
            "IDS_SETTINGS_PERFORMANCE_MEMORY_SAVER_MODE_SETTING_DESCRIPTION",
            "IDS_SETTINGS_PERFORMANCE_PRELOAD_TOGGLE_SUMMARY",
            "IDS_SETTINGS_RESTART_TO_APPLY_CHANGES",
            "IDS_SETTINGS_SAFETY_HUB_VERSION_CARD_HEADER_RESTART",
            "IDS_SETTINGS_SAFETY_HUB_VERSION_CARD_HEADER_UPDATED",
            "IDS_SETTINGS_SAFETY_HUB_VERSION_MODULE_LOWERCASE_NAME",
            "IDS_SETTINGS_SAFETY_HUB_VERSION_MODULE_UPPERCASE_NAME",
            "IDS_SETTINGS_SECURE_DNS_DESCRIPTION",
            "IDS_SETTINGS_SPELLING_PREF_DESC",
            "IDS_SETTINGS_UPGRADE_SUCCESSFUL_RELAUNCH",
            "IDS_SETTINGS_UPGRADE_UPDATING",
            "IDS_SETTINGS_UPGRADE_UPDATING_PERCENT",
            "IDS_SETTINGS_UPGRADE_UP_TO_DATE",
        ),
    },
    "components/components_chromium_strings.grd": {
        "components_chromium_strings.grd": (
            "IDS_ERRORPAGES_SUMMARY_BLOCKED_BY_CLIENT",
            "IDS_ERRORPAGES_SUGGESTION_NETWORK_PREDICTION_BODY",
            "IDS_BLUETOOTH_DEVICE_CHOOSER_AUTHORIZE_BLUETOOTH",
            "IDS_PAGE_INFO_INTERNAL_PAGE",
            "IDS_CRASH_DISABLED_MESSAGE",
            "IDS_ERRORPAGES_SUGGESTION_FIREWALL_CONFIG_HEADER",
            "IDS_SESSION_CRASHED_VIEW_MESSAGE",
            "IDS_FLAGS_UI_RELAUNCH_NOTICE",
            "IDS_VERSION_UI_LICENSE",
        ),
    },
    "components/components_strings.grd": {
        "new_or_sad_tab_strings.grdp": ("IDS_NEW_TAB_OTR_NOT_SAVED",),
    },
}

BRAND = re.compile("Chromium|Chromiu|Chrome(?! Web Store)|क्रोमियम|Xrom")
PROJECT_LINK = re.compile(
    r'<ph name="BEGIN_LINK_CHROMIUM"(?:(?!<ph).)*<ph name="END_LINK_CHROMIUM"',
    re.DOTALL,
)


def rebrand(text, name, *, localized=False):
    if name == "IDS_SAFETY_CHECK_EXTENSIONS_POLICY_VIOLATION":
        return text.replace("Chromium", "Ararat").replace("क्रोमियम", "Ararat")
    credit = PROJECT_LINK.search(text) if name == "IDS_VERSION_UI_LICENSE" else None
    matches = [
        match for match in BRAND.finditer(text)
        if credit is None or not credit.start() <= match.start() < credit.end()
    ]
    if not matches and not localized:
        raise ValueError(f"{name}: no product name in {text!r}")
    for match in reversed(matches):
        text = text[:match.start()] + "Ararat" + text[match.end():]
    return text


def fingerprint(grd_reader, message, name, message_dir):
    grd = (
        '<grit latest_public_release="0" current_release="1">'
        f'<release seq="1"><messages>{message}</messages></release></grit>'
    )
    tree = grd_reader.Parse(StringIO(grd), dir=str(message_dir), skip_validation_checks=True)
    return tree.GetNodeById(name).clique.GetId()


def emit_diff(path, before, after):
    for line in unified_diff(list(StringIO(before)), list(StringIO(after)),
                             fromfile=f"a/{path}", tofile=f"b/{path}", n=1):
        sys.stdout.write(line)
        if not line.endswith("\n"):
            sys.stdout.write("\n\\ No newline at end of file\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("chromium_src", type=Path)
    source = parser.parse_args().chromium_src.resolve()
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(source / "tools/grit"))
    from grit import grd_reader

    for parent, parts in MESSAGES.items():
        grd = source / parent
        fingerprints = {}
        for filename, names in parts.items():
            path = grd.with_name(filename)
            before = path.read_text(encoding="utf-8")
            after = before
            for name in names:
                pattern = rf'(<message name="{name}"[^>]*>)(.*?)</message>'
                candidates = [match for match in re.finditer(pattern, before, re.DOTALL)
                              if "Chromium" in match[2]]
                if name == "IDS_ABANDON_DOWNLOAD_DIALOG_BROWSER_MESSAGE":
                    candidates = [match for match in candidates if "Quit Chromium" in match[2]]
                if name == "IDS_BROWSER_WINDOW_TITLE_FORMAT":
                    candidates = [match for match in candidates if " - Chromium" in match[2]]
                if len(candidates) != 1:
                    raise ValueError(f"{path}: expected one Chromium message for {name}")
                match, = candidates
                message = match[1] + rebrand(match[2], name) + "</message>"
                after = after.replace(match[0], message, 1)
                if 'translateable="false"' not in match[1]:
                    old_id = fingerprint(grd_reader, match[0], name, path.parent)
                    new_id = fingerprint(grd_reader, message, name, path.parent)
                    previous = fingerprints.setdefault(old_id, (new_id, name))
                    if old_id == new_id or previous[0] != new_id:
                        raise ValueError(f"{path}: inconsistent fingerprint for {name}")
            emit_diff(path.relative_to(source), before, after)

        for entry in ElementTree.parse(grd).findall("translations/file"):
            path = grd.parent / entry.attrib["path"]
            before = path.read_text(encoding="utf-8")
            after = before
            for old_id, (new_id, name) in fingerprints.items():
                pattern = rf'<translation id="{old_id}">(.*?)</translation>'
                matches = list(re.finditer(pattern, before, re.DOTALL))
                if len(matches) != 1 or f'id="{new_id}"' in after:
                    raise ValueError(f"{path}: cannot replace the fingerprint for {name}")
                match, = matches
                translation = rebrand(match[1], name, localized=True)
                after = after.replace(match[0], f'<translation id="{new_id}">{translation}</translation>', 1)
            emit_diff(path.relative_to(source), before, after)


if __name__ == "__main__":
    main()
