import re
import subprocess
import sys
from pathlib import Path


root = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[2])
files = [
    name
    for name in subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z"], capture_output=True, text=True, check=True
    ).stdout.split("\0")
    if name
]
tracked = set(files)
errors = []

UNTRANSLATED = re.compile(
    r"docs/HANDOVER\.md|docs/reviews/.*-codex\.md"
    r"|\.specify/.*|\.(agents|claude)/skills/speckit-[^/]+/.*|backlog/.*"
)
for name in files:
    if name.endswith(".md") and not name.endswith(".ja.md") and not UNTRANSLATED.fullmatch(name):
        if name[:-3] + ".ja.md" not in tracked:
            errors.append(f"{name}: no Japanese translation {name[:-3]}.ja.md")

CODE = {".swift", ".rs", ".h", ".c", ".cc", ".m", ".mm", ".py", ".sh", ".rb", ".js", ".mjs",
        ".gn", ".toml", ".yml", ".yaml", ".nix", ".jq", ".patch"}
LEGACY_SYNC = """
run_sync_cycle run_credential_sync restore_sync_group prepare_sync_genesis confirm_provision
sync_pending sync_attempts sync_check_progress sync_writer_state sync_writer_progress sync_can_change_membership
sync_pins_available sync_initial_lease sync_clear_archive_preview confirm_sync_clear_archive discard_sync_edit
open_sync_pins_fixture initial_backup_matches initial_preview initial_acquire initial_renew initial_release
initial_cancel initial_begin initial_checkpoint initial_reapprove release_initial_id resume_initial
device_status removal_candidates sync_reset_proof begin_sync_reset
begin_candidate_reset pending_sync_reset finish_sync_reset sync_restored_writer fence_sync_restore
prepare_sync_replacement replace_sync_writer reenrollment_preview begin_reenrollment start_sync_recovery
check_recovery_candidate recovery_candidates recovery_devices recovery_streams verify_recovery_cut
begin_rotation_upload begin_recovery_upload advance_sync_rotation
lease_id restored_id replacement_id prior_credentials joined_group candidate_credential
""".split()
legacy_names = LEGACY_SYNC + [re.sub(r"_(.)", lambda m: m[1].upper(), name) for name in LEGACY_SYNC]
legacy_api = re.compile(r"\b(?:" + "|".join(legacy_names) +
                        r"|(?:syncActive|sync_active)(?=\s*\()|(?<=\.)(?:initialStep|initial_step|ackEpoch|ack_epoch|admit)"
                        r"|confirm(?=\s*\(\s*candidate:))\b")
VENDORED = ("engine/patches/ungoogled/",)
CJK = re.compile(r"[　-ヿ㐀-䶿一-鿿＀-￯]")
# shortcut: strips one-line quoted literals only, so Japanese inside a multiline string
# literal is reported too; parse each language's strings if one ever needs that.
LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'')
for name in files:
    path = root / name
    if name.startswith(VENDORED) or not path.is_file():
        continue
    text = path.read_text(encoding="utf-8", errors="replace")
    if Path(name).suffix not in CODE and not text.startswith("#!"):
        continue
    if name.startswith("macos/Sources/") and path.suffix == ".swift":
        for match in legacy_api.finditer(text):
            number = text.count("\n", 0, match.start()) + 1
            errors.append(f"{name}:{number}: legacy sync API {match[0]}")
    translation_patch = False
    for number, line in enumerate(text.splitlines(), 1):
        if path.suffix == ".patch" and line.startswith(("--- a/", "+++ b/")):
            translation_patch = line.endswith(".xtb")
        if translation_patch and line.startswith((" ", "+", "-")):
            continue
        if CJK.search(LITERAL.sub("", line)):
            errors.append(f"{name}:{number}: Japanese outside a string literal; write comments in English")

LAYER_INCLUDE = re.compile(r'^\+\s*#\s*(?:include|import)\s+"(ararat/[^"]+)"')
PUBLIC_HEADERS = {
    "ararat/core/ararat_hooks.h",
    "ararat/core/ararat_profile_access.h",
    "ararat/core/ararat_protected_media_renderer.h",
    "ararat/core/ararat_update_hooks.h",
    "ararat/core/public/AraratEngine.h",
}
for name in files:
    if not name.startswith("engine/patches/ararat/"):
        continue
    if Path(name).name[:1].isdigit():
        errors.append(f"{name}: engine/patches/series sets the order; drop the number prefix")
    for number, line in enumerate((root / name).read_text(encoding="utf-8").splitlines(), 1):
        header = LAYER_INCLUDE.match(line)
        if header and header.group(1) not in PUBLIC_HEADERS:
            errors.append(f"{name}:{number}: {header.group(1)} is not a public Ararat hook or API header")

DEV_TOOL_LICENSES = {
    f"third_party/{project}/{file}"
    for project in ("spec-kit", "spec-kit-preset-design-diagrams", "spec-kit-screen-flow")
    for file in ("LICENSE", "NOTICE")
}
bundler = root / "macos/scripts/bundle-app.sh"
bundled = bundler.read_text(encoding="utf-8") if bundler.is_file() else ""
for name in files:
    if name.startswith("third_party/") and name not in DEV_TOOL_LICENSES and f"/../{name}" not in bundled:
        errors.append(f"{name}: macos/scripts/bundle-app.sh does not copy it into the app")

if errors:
    print("\n".join(errors), file=sys.stderr)
sys.exit(1 if errors else 0)
