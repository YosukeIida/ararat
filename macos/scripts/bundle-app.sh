#!/bin/bash
set -euo pipefail

usage() {
  cat <<'USAGE'
usage: bundle-app.sh [--release] <engine-app> <out-dir>

Builds Ararat.app or Ararat Preview.app using the matching SwiftPM executable
and Sparkle framework. Development bundles use ad-hoc signing.
ARARAT_FEED_URL (Stable) or ARARAT_PREVIEW_FEED_URL (Preview), together
with ARARAT_ED_PUBLIC_KEY, enable updating.
ARARAT_VERSION sets the version and channel (X.Y.Z for stable,
X.Y.Z-preview.N for preview). Unversioned builds use 0.0.0-dev.
ARARAT_BUILD_VERSION overrides CFBundleVersion and is required for updates.
ARARAT_CORRESPONDING_SOURCE_URL is the HTTPS address of the release source archive.

With --release, set both version variables and use a clean checkout. The script
requires the self-signed ARARAT_RELEASE_IDENTITY (default: Ararat Release Signing).
ARARAT_SIGNING_KEYCHAIN can scope lookup and signing to a specific keychain.
The script verifies the engine tree and emits Corresponding Source before bundling.
USAGE
}

die() { printf 'bundle-app: %s\n' "$*" >&2; exit 1; }

[[ "${1:-}" == "-h" || "${1:-}" == "--help" ]] && { usage; exit 0; }
release=0
if [[ "${1:-}" == --release ]]; then
  release=1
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
sign_args=(--force --sign -)
if [[ "$release" == 1 ]]; then
  [[ -n "${ARARAT_VERSION:-}" && -n "$build_version" ]] ||
    die "--release requires ARARAT_VERSION and ARARAT_BUILD_VERSION"
  [[ "$build_version" =~ ^[0-9]+$ ]] || die "--release requires an integer ARARAT_BUILD_VERSION"
  identity_name="${ARARAT_RELEASE_IDENTITY:-Ararat Release Signing}"
  [[ "$identity_name" != - ]] || die "--release requires a signing identity"
  lookup_args=(find-identity -p codesigning)
  if [[ -n "${ARARAT_SIGNING_KEYCHAIN:-}" ]]; then
    lookup_args+=("$ARARAT_SIGNING_KEYCHAIN")
  fi
  # Resolve the exact certificate so codesign cannot select a partial name match.
  identity_hash="$(security "${lookup_args[@]}" |
    ARARAT_RELEASE_IDENTITY="$identity_name" awk '
      length($2) == 40 && $2 ~ /^[[:xdigit:]]+$/ {
        name = substr($0, index($0, "\""))
        sub(/[[:space:]]+\(CSSMERR_[A-Z0-9_]+\)[[:space:]]*$/, "", name)
        if (name == "\"" ENVIRON["ARARAT_RELEASE_IDENTITY"] "\"" && !seen[$2]++) print $2
      }
    ')" || die "could not look up the release signing identity"
  [[ -n "$identity_hash" ]] || die "release signing identity not found: $identity_name"
  [[ "$identity_hash" != *$'\n'* ]] || die "ambiguous release signing identity: $identity_name"
  sign_args=(--force --sign "$identity_hash")
  if [[ -n "${ARARAT_SIGNING_KEYCHAIN:-}" ]]; then
    sign_args+=(--keychain "$ARARAT_SIGNING_KEYCHAIN")
  fi
fi
if [[ -n "$build_version" && ! "$build_version" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
  die "expected a numeric ARARAT_BUILD_VERSION"
fi
feed_url="${ARARAT_FEED_URL:-}"
feed_variable=ARARAT_FEED_URL
if [[ "$release_channel" == preview ]]; then
  feed_url="${ARARAT_PREVIEW_FEED_URL:-}"
  feed_variable=ARARAT_PREVIEW_FEED_URL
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
products_dir="$(swift build -c release --show-bin-path --package-path "$package_dir")"
exe="$products_dir/Ararat"

# The engine's entitlements live in its source tree (the ad-hoc engine build
# signs nothing, so no compiled copies exist under out/); gen/chrome would
# carry them only in a build that signs.
engine_src="$(cd -- "$engine_layout/../../.." && pwd)"
if [[ "$release" == 1 ]]; then
  changes="$(git -C "$package_dir" status --porcelain --untracked-files=normal)"
  [[ -z "$changes" ]] || die "use a clean checkout before bundling a release (including untracked files)"
  env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin ARARAT_SRC_DIR="$engine_src" \
    ARARAT_BUILD_ROOT="$(dirname -- "$engine_src")" \
    /bin/bash "$package_dir/../engine/scripts/series-check" --release
elif [[ ! -x "$exe" ]]; then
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

if [[ "$release" == 1 ]]; then
  /bin/bash "$package_dir/../engine/scripts/corresponding-source" "$out_dir/Ararat-source"
fi

scratch="$(mktemp -d "$out_dir/.bundle-app.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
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
ditto "$sparkle" "$app/Contents/Frameworks/Sparkle.framework"
check_bundle_links "$app"
cp -- "$package_dir/../LICENSE" "$app/Contents/Resources/Ararat-LICENSE.txt"
cp -- "$package_dir/../third_party/ardia/LICENSE" "$app/Contents/Resources/Ardia-LICENSE.txt"
cp -- "$package_dir/../third_party/ardia/LICENSE.Apache-2.0" "$app/Contents/Resources/Ardia-LICENSE.Apache-2.0.txt"
cp -- "$package_dir/../third_party/ardia/NOTICE" "$app/Contents/Resources/Ardia-NOTICE.txt"
cp -- "$package_dir/../third_party/cra/LICENSE" "$app/Contents/Resources/Cra-LICENSE.txt"
cp -- "$package_dir/../third_party/yab/LICENSE" "$app/Contents/Resources/Yab-LICENSE.txt"
cp -- "$package_dir/../third_party/yab/NOTICE" "$app/Contents/Resources/Yab-NOTICE.txt"
cp -- "$package_dir/.build/artifacts/sparkle/Sparkle/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE.txt"
for language in en ja; do
  resources="$app/Contents/Resources/$language.lproj"
  mkdir -p -- "$resources"
  cp -- "$package_dir/Resources/$language.lproj/SidebarAccessibility.strings" "$resources/"
done

plist="$app/Contents/Info.plist"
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

entitlements() {
  local name="$1"
  local dst="$scratch/$name.plist" keys key value drop
  cp -- "$ent_dir/$name.plist" "$dst" || return 1
  keys="$(plutil -convert xml1 -o - "$dst" | sed -n 's/^[[:space:]]<key>\(.*\)<\/key>$/\1/p')" || return 1
  # Signing without an Apple team cannot carry these entitlements.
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
  printf '%s\n' "$dst"
}

sign() {
  local path="$1" name="${2:-}" ent_file
  local args=("${sign_args[@]}")
  if [[ -n "$name" ]]; then
    ent_file="$(entitlements "$name")"
    args+=(--entitlements "$ent_file")
  fi
  codesign "${args[@]}" "$path" || die "could not sign $path"
  if [[ "$release" == 1 ]]; then
    codesign -v -R "=certificate leaf = H\"$identity_hash\"" "$path" ||
      die "release signature does not match $identity_name: $path"
  fi
}

. "$script_dir/sign-bundle.sh"
sign_bundle "$app"
rm -rf -- "$destination"
/bin/mv -h -- "$app" "$destination"
printf 'bundle-app: %s ready\n' "$destination"
