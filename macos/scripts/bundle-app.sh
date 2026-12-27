#!/bin/bash
set -euo pipefail

usage() {
  cat <<'USAGE'
usage: bundle-app.sh [--release] <engine-app> <out-dir>

Builds Ararat.app or Ararat Preview.app using the matching SwiftPM executable
and Sparkle framework. ARARAT_FEED_URL (Stable) or ARARAT_PREVIEW_FEED_URL
(Preview) and ARARAT_ED_PUBLIC_KEY enable updating.
ARARAT_VERSION sets the version and channel (X.Y.Z for stable,
X.Y.Z-preview.N for preview). Unversioned builds use 0.0.0-dev.
ARARAT_BUILD_VERSION overrides CFBundleVersion and is required for updates.
ARARAT_CORRESPONDING_SOURCE_URL is the HTTPS address of the release source archive.

Without ARARAT_SIGNING_IDENTITY the bundle is ad-hoc signed. Set it to a
"Developer ID Application: Name (TEAMID)" identity or its SHA-1 to sign with
hardened runtime and the Developer ID provisioning profile
$ARARAT_PROFILE_DIR/<bundle ID>.provisionprofile (default directory:
~/.config/ararat/signing).

With --release, set both version variables and ARARAT_SIGNING_IDENTITY, and use
a clean checkout. The script verifies the engine tree and emits Corresponding
Source before bundling.
USAGE
}

die() { printf 'bundle-app: %s\n' "$*" >&2; exit 1; }

[[ "${1:-}" == "-h" || "${1:-}" == "--help" ]] && { usage; exit 0; }
vm_build=
release=0
if [[ "${1:-}" == --release ]]; then
  release=1
  shift
elif [[ "${1:-}" == --vm-update ]]; then
  vm_build=1
  shift
fi
[[ $# == 2 ]] || { usage >&2; exit 2; }
[[ -n "$2" ]] || die "empty out-dir"

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
package_dir="$(cd -- "$script_dir/.." && pwd)"
. "$script_dir/release-version.sh"
release_version=0.0.0-dev
release_channel=stable
build_version="${ARARAT_BUILD_VERSION:-}"
if [[ "${ARARAT_VERSION+x}" ]]; then
  parse_release_tag "v$ARARAT_VERSION" || die "expected X.Y.Z or X.Y.Z-preview.N in ARARAT_VERSION"
fi
set_release_identity
if [[ "$release" == 1 ]]; then
  [[ -n "${ARARAT_VERSION:-}" && -n "$build_version" ]] ||
    die "--release requires ARARAT_VERSION and ARARAT_BUILD_VERSION"
  [[ "$build_version" =~ ^[0-9]+$ ]] || die "--release requires an integer ARARAT_BUILD_VERSION"
  [[ -n "${ARARAT_SIGNING_IDENTITY:-}" ]] || die "--release requires ARARAT_SIGNING_IDENTITY"
fi
identity_hash=-
team=
if [[ -n "${ARARAT_SIGNING_IDENTITY:-}" ]]; then
  identity="$(security find-identity -v -p codesigning | awk '
    length($2) == 40 && $2 ~ /^[[:xdigit:]]+$/ {
      name = substr($0, index($0, "\"") + 1)
      sub(/"[^"]*$/, "", name)
      if ((name == ENVIRON["ARARAT_SIGNING_IDENTITY"] || $2 == toupper(ENVIRON["ARARAT_SIGNING_IDENTITY"])) && !seen[$2]++)
        print $2 "\t" name
    }
  ')" || die "could not look up the signing identity"
  [[ -n "$identity" ]] || die "no valid signing identity: $ARARAT_SIGNING_IDENTITY"
  [[ "$identity" != *$'\n'* ]] || die "ambiguous signing identity: $ARARAT_SIGNING_IDENTITY"
  identity_hash="${identity%%$'\t'*}"
  identity_name="${identity#*$'\t'}"
  developer_id='^Developer ID Application: .+ \(([A-Z0-9]{10})\)$'
  [[ "$identity_name" =~ $developer_id ]] || die "not a Developer ID Application identity: $identity_name"
  team="${BASH_REMATCH[1]}"
  profile="${ARARAT_PROFILE_DIR:-$HOME/.config/ararat/signing}/$bundle_id.provisionprofile"
  [[ -f "$profile" && -r "$profile" ]] || die "missing provisioning profile: $profile"
fi
if [[ -n "$build_version" && ! "$build_version" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
  die "expected a numeric ARARAT_BUILD_VERSION"
fi
feed_url="${!feed_variable:-}"
if [[ "$release_channel" == preview ]]; then
  [[ -z "${ARARAT_FEED_URL:-}" || "$feed_url" != "$ARARAT_FEED_URL" ]] ||
    die "Preview and Stable must use separate Sparkle feeds"
fi
if [[ -n "$feed_url" || -n "${ARARAT_ED_PUBLIC_KEY:-}" ]]; then
  [[ -n "$feed_url" && -n "${ARARAT_ED_PUBLIC_KEY:-}" && -n "$build_version" ]] ||
    die "updates require $feed_variable, ARARAT_ED_PUBLIC_KEY and ARARAT_BUILD_VERSION"
  . "$script_dir/configure-updates.sh"
  validate_update_configuration "$feed_url"
fi

engine_layout="$(cd -- "$1" && pwd)"
engine_app="$(cd -P -- "$engine_layout" && pwd -P)"
[[ -d "$engine_app/Contents/MacOS" ]] || die "no engine app: $engine_app"

prepare_output_dir() (
  path="$1"
  if [[ ! -d "$path" ]]; then
    parent="$(prepare_output_dir "$(dirname -- "$path")")" || exit 1
    path="$parent/$(basename -- "$path")"
    mkdir -- "$path" || die "cannot create output directory: $path"
  fi
  cd -P -- "$path" || die "cannot enter output directory: $path"
  path="$(pwd -P)" || die "cannot resolve output directory: $path"
  case "$path/" in "$engine_app/"*) die "output directory is inside the engine: $path" ;; esac
  printf '%s\n' "$path"
)

out_dir="$(prepare_output_dir "$2")"
destination="$out_dir/$app_name.app"
case "$engine_app/" in "$destination/"*) die "output bundle contains the engine: $destination" ;; esac
artifacts="$package_dir/.build"
if [[ -n "$vm_build" ]]; then
  [[ "$release_channel" == preview && "$feed_url" == http://localhost:8765/appcast.xml && -z "$team" ]] ||
    die "expected ad-hoc localhost Preview for VM update"
  artifacts="${package_dir%/*}/.scratch/sparkle-build"
  products_dir="$(swift build --scratch-path "$artifacts" --show-bin-path --package-path "$package_dir")"
else
  products_dir="$(swift build -c release --show-bin-path --package-path "$package_dir")"
fi
exe="$products_dir/Ararat"

# The engine's entitlements live in its source tree (the ad-hoc engine build
# signs nothing, so no compiled copies exist under out/); gen/chrome would
# carry them only in a build that signs.
engine_src="$(cd -- "$engine_layout/../../.." && pwd)"
if [[ "$release" == 1 ]]; then
  changes="$(git -C "$package_dir" status --porcelain --untracked-files=normal)"
  [[ -z "$changes" ]] || die "use a clean checkout before bundling a release (including untracked files)"
  scratch_root="${package_dir%/*}/.scratch"
  mkdir -p -- "$scratch_root"
  env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin TMPDIR="$scratch_root" ARARAT_SRC_DIR="$engine_src" \
    ARARAT_BUILD_ROOT="$(dirname -- "$engine_src")" \
    /bin/bash "$package_dir/../engine/scripts/series-check" --release
elif [[ -z "$vm_build" && ! -x "$exe" ]]; then
  products_dir="$(swift build -c debug --show-bin-path --package-path "$package_dir")"
  exe="$products_dir/Ararat"
fi
[[ -x "$exe" ]] || die "no Ararat executable: run swift build -c release in $package_dir"

ent_dir="$engine_src/chrome/app"
for name in app-entitlements helper-renderer-entitlements helper-gpu-entitlements; do
  [[ -r "$ent_dir/$name.plist" ]] || die "missing $ent_dir/$name.plist"
done

products_dir="$(cd -- "$(dirname -- "$exe")" && pwd -P)"
sparkle="$products_dir/Sparkle.framework"
[[ -d "$sparkle" ]] || die "missing Sparkle.framework in $products_dir"

scratch="$(mktemp -d "$out_dir/.bundle-app.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT

if [[ -n "$team" ]]; then
  profile_plist="$scratch/profile.plist"
  security cms -D -i "$profile" > "$profile_plist" || die "cannot decode provisioning profile: $profile"
  profile_value() { /usr/libexec/PlistBuddy -c "Print :$1" "$profile_plist" 2>/dev/null; }
  [[ "$(profile_value ProvisionsAllDevices)" == true ]] || die "not a Developer ID provisioning profile: $profile"
  [[ "$(profile_value TeamIdentifier:0)" == "$team" ]] || die "provisioning profile is not for team $team: $profile"
  [[ "$(profile_value Entitlements:com.apple.application-identifier)" == "$team.$bundle_id" ]] ||
    die "provisioning profile is not for $team.$bundle_id: $profile"
  keychain_group="$team.$bundle_id.sync"
  allowed=0
  while IFS= read -r pattern; do
    pattern="${pattern#"${pattern%%[![:space:]]*}"}"
    case "$pattern" in
      "$keychain_group") allowed=1 ;;
      *\*) [[ "$keychain_group" != "${pattern%\*}"* ]] || allowed=1 ;;
    esac
  done < <(profile_value Entitlements:keychain-access-groups | sed '1d;$d')
  [[ "$allowed" == 1 ]] || die "provisioning profile does not allow keychain group $keychain_group: $profile"
fi

if [[ "$release" == 1 ]]; then
  /bin/bash "$package_dir/../engine/scripts/corresponding-source" "$out_dir/Ararat-source"
fi
app="$scratch/$app_name.app"
cp -R -- "$engine_app" "$app"

check_bundle_links() {
  /usr/bin/perl -MCwd=abs_path -MFile::Find -e '
    my $root = abs_path(shift);
    find({no_chdir => 1, wanted => sub {
      return unless -l $_;
      my $target = abs_path($_);
      die "bundle-app: symlink escapes the staged bundle: $_\n"
        unless readlink($_) !~ m{^/} && defined($target) && index("$target/", "$root/") == 0;
    }}, $root);
  ' "$1"
}
check_bundle_links "$app"

rm -f -- "$app/Contents/MacOS/Chromium"
cp -- "$exe" "$app/Contents/MacOS/Ararat"
if LC_ALL=C grep -aqF ARARAT_SPARKLE_VM_ONLY "$app/Contents/MacOS/Ararat"; then
  [[ -n "$vm_build" ]] || die "refusing VM update executable"
else
  [[ $? == 1 && -z "$vm_build" ]] || die "cannot verify executable for bundle"
fi
ditto "$sparkle" "$app/Contents/Frameworks/Sparkle.framework"
check_bundle_links "$app"
cp -- "$package_dir/../LICENSE" "$app/Contents/Resources/Ararat-LICENSE.txt"
cp -- "$package_dir/../third_party/ardia/LICENSE" "$app/Contents/Resources/Ardia-LICENSE.txt"
cp -- "$package_dir/../third_party/ardia/LICENSE.Apache-2.0" "$app/Contents/Resources/Ardia-LICENSE.Apache-2.0.txt"
cp -- "$package_dir/../third_party/ardia/NOTICE" "$app/Contents/Resources/Ardia-NOTICE.txt"
cp -- "$package_dir/../third_party/compass/LICENSE" "$app/Contents/Resources/Compass-LICENSE.txt"
cp -- "$package_dir/../third_party/cra/LICENSE" "$app/Contents/Resources/Cra-LICENSE.txt"
cp -- "$package_dir/../third_party/yab/LICENSE" "$app/Contents/Resources/Yab-LICENSE.txt"
cp -- "$package_dir/../third_party/yab/NOTICE" "$app/Contents/Resources/Yab-NOTICE.txt"
cp -- "$package_dir/../third_party/rust-sync/NOTICE" "$app/Contents/Resources/Rust-Sync-NOTICE.txt"
cp -- "$artifacts/artifacts/sparkle/Sparkle/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE.txt"
for language in en ja; do
  resources="$app/Contents/Resources/$language.lproj"
  mkdir -p -- "$resources"
  cp -- "$package_dir/Resources/$language.lproj/SidebarAccessibility.strings" "$resources/"
done

plist="$app/Contents/Info.plist"
minimum_macos="$("$script_dir/minimum-macos.sh")"
plutil -replace LSMinimumSystemVersion -string "$minimum_macos" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleExecutable Ararat" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleName $app_name" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName $app_name" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_id" "$plist"
# Why not rebuild Assets.car with our AppIcon: its "Icon" image is the document badge the UTTypes use.
# Without CFBundleIconName, macOS takes the app icon from CFBundleIconFile (app.icns) instead.
icon=AppIcon
if [[ "$release_channel" == preview ]]; then
  icon=AppIconPreview
  plutil -replace CrProductDirName -string "$app_name" "$plist"
  # Why keep http and https: LaunchServices needs both for an explicit default-browser request.
  [[ "$(plutil -extract CFBundleURLTypes.2.CFBundleURLSchemes.0 raw -o - "$plist")" == chromium ]] ||
    die "expected the engine's chromium direct-launch URL type"
  plutil -remove CFBundleURLTypes.2 "$plist"
  # Why rewrite nested IDs: the alerts helpers own a notification center per bundle ID.
  find "$app/Contents" -type f -name Info.plist -print0 |
    while IFS= read -r -d '' nested_plist; do
      if id="$(plutil -extract CFBundleIdentifier raw -expect string -o - "$nested_plist" 2>/dev/null)"; then
        case "$id" in
          org.chromium.Chromium|org.chromium.Chromium.*)
            plutil -replace CFBundleIdentifier -string "$bundle_id${id#org.chromium.Chromium}" "$nested_plist"
            ;;
        esac
      fi
    done
fi
cp -- "$package_dir/Resources/$icon.icns" "$app/Contents/Resources/app.icns"
plutil -remove CFBundleIconName "$plist"

helpers="$app/Contents/Frameworks/Chromium Framework.framework/Versions/Current/Helpers"
for helper in "$helpers"/Chromium\ Helper*.app; do
  helper_plist="$helper/Contents/Info.plist"
  helper_name="${helper##*/}"
  helper_name="$app_name${helper_name#Chromium}"
  plutil -replace CFBundleName -string "${helper_name%.app}" "$helper_plist"
  plutil -replace CFBundleDisplayName -string "${helper_name%.app}" "$helper_plist"
  case "$helper_name" in
    *"Helper (Alerts).app"|*"Helper (Aperitif Alerts).app")
      resources="$helper/Contents/Resources"
      plutil -replace CFBundleDisplayName -string "$app_name" "$resources/base.lproj/InfoPlist.strings"
      plutil -remove CFBundleIconName "$helper_plist"
      cp -- "$package_dir/Resources/$icon.icns" "$resources/app.icns"
      ;;
  esac
done

# Why keep the original value: the launcher must load the exact Chromium build it ships.
framework_version="$(plutil -extract CFBundleShortVersionString raw -expect string -o - "$plist")"
[[ -f "$app/Contents/Frameworks/Chromium Framework.framework/Versions/$framework_version/Chromium Framework" ]] ||
  die "missing Chromium framework for version $framework_version"
plutil -insert AraratChromiumVersion -string "$framework_version" "$plist"
plutil -replace CFBundleShortVersionString -string "$release_version" "$plist"

for key in SUFeedURL SUPublicEDKey AraratUpdateChannel SURequireSignedFeed SUVerifyUpdateBeforeExtraction SUSignedFeedFailureExpirationInterval; do
  if plutil -extract "$key" xml1 -o /dev/null "$plist" 2>/dev/null; then
    plutil -remove "$key" "$plist"
  fi
done
if [[ "$release_channel" == preview ]]; then
  plutil -insert AraratUpdateChannel -string "$release_channel" "$plist"
fi
if [[ -n "$build_version" ]]; then
  plutil -replace CFBundleVersion -string "$build_version" "$plist"
fi
if [[ -n "${ARARAT_CORRESPONDING_SOURCE_URL:-}" ]]; then
  [[ "$ARARAT_CORRESPONDING_SOURCE_URL" == https://?* ]] || die "set an HTTPS source archive URL"
  plutil -insert AraratCorrespondingSourceURL -string "$ARARAT_CORRESPONDING_SOURCE_URL" "$plist"
elif [[ "$release" == 1 ]]; then
  plutil -insert AraratLocalCorrespondingSource -bool true "$plist"
fi
if [[ -n "$feed_url" ]]; then
  configure_updates "$plist" "$feed_url"
fi

declared="$(plutil -extract LSMinimumSystemVersion raw -expect string -o - "$plist")"
minos="$(vtool -show-build "$app/Contents/MacOS/Ararat" |
  awk '$1 == "cmd" { build = $2 == "LC_BUILD_VERSION" } build && $1 == "minos" { print $2 }' | sort -u)"
[[ "$declared" == "$minimum_macos" && "$declared" == "$minos" ]] ||
  die "LSMinimumSystemVersion $declared, Ararat LC_BUILD_VERSION minos '$minos', Package.swift $minimum_macos must match"

entitlements() {
  local name="$1"
  local src="$ent_dir/$name.plist" dst="$scratch/$name.plist" keys key value drop
  [[ "$name" != helper-entitlements ]] || src="$package_dir/Resources/$name.plist"
  cp -- "$src" "$dst" || return 1
  keys="$(plutil -convert xml1 -o - "$dst" | sed -n 's/^[[:space:]]<key>\(.*\)<\/key>$/\1/p')" || return 1
  # Without a team, ad-hoc signing cannot carry these entitlements.
  while IFS= read -r key; do
    [[ -n "$key" ]] || continue
    drop=0
    case "$key" in
      com.apple.application-identifier|keychain-access-groups|\
com.apple.developer.web-browser.public-key-credential|\
com.apple.developer.associated-domains*)
        drop=1 ;;
      *)
        value="$(/usr/libexec/PlistBuddy -c "Print :$key" "$dst")" || return 1
        if [[ "$value" == *TeamIdentifierPrefix* || "$value" == *"\${CHROMIUM_TEAM_ID}"* ]]; then
          drop=1
        fi
        ;;
    esac
    if [[ "$drop" == 1 ]]; then
      /usr/libexec/PlistBuddy -c "Delete :$key" "$dst" || return 1
      printf 'bundle-app: dropped %s from %s\n' "$key" "$name" >&2
    fi
  done <<< "$keys"
  if [[ -n "$team" && "$name" == app-entitlements ]]; then
    /usr/libexec/PlistBuddy \
      -c "Add :com.apple.application-identifier string $team.$bundle_id" \
      -c "Add :com.apple.developer.team-identifier string $team" \
      -c "Add :keychain-access-groups array" \
      -c "Add :keychain-access-groups:0 string $keychain_group" "$dst" >&2 || return 1
  fi
  printf '%s\n' "$dst"
}

sign() {
  local path="$1" name="${2:-}" ent_file
  local args=(--force --sign "$identity_hash")
  if [[ -n "$team" ]]; then
    args+=(--options runtime)
    if [[ "$release" == 1 ]]; then args+=(--timestamp); else args+=(--timestamp=none); fi
  fi
  if [[ -n "$name" ]]; then
    ent_file="$(entitlements "$name")" || die "could not prepare $name"
    args+=(--entitlements "$ent_file")
  fi
  codesign "${args[@]}" "$path" || die "could not sign $path"
  if [[ -n "$team" ]]; then
    codesign -v -R "=certificate leaf = H\"$identity_hash\"" "$path" ||
      die "signature does not match $identity_name: $path"
  fi
}

check_team_signatures() {
  local app="$1" file info bundle entitlements key
  while IFS= read -r file; do
    info="$(codesign -dv --verbose=4 "$file" 2>&1)" || die "unsigned Mach-O: $file"
    grep -qx "TeamIdentifier=$team" <<< "$info" || die "Mach-O not signed by team $team: $file"
    grep -Eq '^CodeDirectory .* flags=0x[[:xdigit:]]+\([^)]*runtime' <<< "$info" ||
      die "Mach-O lacks hardened runtime: $file"
  done < <(find "$app" -type f -exec file -F $'\t' --mime-type {} + |
    awk -F '\t' '$2 ~ /application\/x-mach-binary/ { print $1 }')
  entitlements="$scratch/signed-entitlements.plist"
  for bundle in "$app" "$app/Contents/Frameworks/Chromium Framework.framework/Versions/Current/Helpers"/*.app; do
    codesign -d --entitlements - --xml "$bundle" > "$entitlements" 2>/dev/null || die "cannot read entitlements: $bundle"
    for key in com.apple.application-identifier com.apple.developer.team-identifier keychain-access-groups; do
      if [[ "$bundle" == "$app" ]]; then
        /usr/libexec/PlistBuddy -c "Print :$key" "$entitlements" > /dev/null 2>&1 || die "app lacks $key"
      elif [[ -s "$entitlements" ]] && /usr/libexec/PlistBuddy -c "Print :$key" "$entitlements" > /dev/null 2>&1; then
        die "helper carries $key: $bundle"
      fi
    done
  done
}

. "$script_dir/sign-bundle.sh"
if [[ -n "$team" ]]; then
  cp -- "$profile" "$app/Contents/embedded.provisionprofile"
fi
sign_bundle "$app"
if [[ -n "$team" ]]; then
  check_team_signatures "$app"
fi
rm -rf -- "$destination"
/bin/mv -h -- "$app" "$destination"
printf 'bundle-app: %s ready\n' "$destination"
