#!/bin/bash
set -euo pipefail

bundler="${1:-$(dirname -- "${BASH_SOURCE[0]}")/bundle-app.sh}"
bundler="$(cd -- "$(dirname -- "$bundler")" && pwd)/$(basename -- "$bundler")"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/test-bundle-app.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
unset ARARAT_RELEASE_IDENTITY ARARAT_SIGNING_KEYCHAIN ARARAT_FEED_URL ARARAT_PREVIEW_FEED_URL \
  ARARAT_ED_PUBLIC_KEY ARARAT_CORRESPONDING_SOURCE_URL ARARAT_VERSION ARARAT_BUILD_VERSION

engine="$scratch/engine/Chromium.app"
input="$scratch/source/out/Ararat/Chromium.app"
mkdir -p "$engine/Contents/MacOS" "$(dirname -- "$input")" "$scratch/source/chrome/app" \
  "$scratch/bin" "$scratch/products/Sparkle.framework"
printf 'original Chromium\n' > "$engine/Contents/MacOS/Chromium"
cp -R "$engine" "$scratch/original.app"
ln -s "$engine" "$input"
for name in app-entitlements helper-renderer-entitlements helper-gpu-entitlements; do
  plutil -create xml1 "$scratch/source/chrome/app/$name.plist"
done

export STUB_IDENTITIES="$scratch/identities" STUB_LOOKUPS="$scratch/lookups" STUB_SIGNED="$scratch/signed"
export STUB_LEAVES="$scratch/leaves"
: > "$STUB_LOOKUPS"
: > "$STUB_SIGNED"
: > "$STUB_LEAVES"
cat > "$scratch/bin/security" <<'EOF'
#!/bin/bash
set -euo pipefail
[[ "$*" == "find-identity -p codesigning${ARARAT_SIGNING_KEYCHAIN:+ $ARARAT_SIGNING_KEYCHAIN}" ]] || exit 1
printf '%s\n' "$*" >> "$STUB_LOOKUPS"
cat "$STUB_IDENTITIES"
EOF
cat > "$scratch/bin/codesign" <<'EOF'
#!/bin/bash
set -euo pipefail
if [[ "$1" == --verify ]]; then
  [[ $# == 4 && "$2 $3" == '--deep --strict' ]] || exit 1
  printf 'verified %s\n' "${4##*/}" >> "$STUB_SIGNED"
  exit 0
fi
if [[ "$1" == -v ]]; then
  [[ $# == 4 && "$2" == -R && "$3" == "=certificate leaf = H\"$STUB_CERTIFICATE\"" && -e "$4" ]] || exit 1
  [[ "${4##*/}" != "${STUB_WRONG_LEAF:-}" ]] || exit 1
  printf '%s\n' "${4##*/}" >> "$STUB_LEAVES"
  exit 0
fi
[[ "$1 $2 $3" == "--force --sign ${STUB_CERTIFICATE:--}" ]] || exit 1
shift 3
if [[ -n "${STUB_KEYCHAIN:-}" ]]; then
  [[ "$1" == --keychain && "$2" == "$STUB_KEYCHAIN" ]] || exit 1
  shift 2
fi
if [[ "$1" == --entitlements ]]; then
  [[ -r "$2" ]] || exit 1
  shift 2
fi
[[ $# == 1 && -e "$1" ]] || exit 1
printf '%s\n' "${1##*/}" >> "$STUB_SIGNED"
EOF
cat > "$scratch/bin/swift" <<'EOF'
#!/bin/bash
printf '%s/products\n' "$(cd "$(dirname "$0")/.." && pwd -P)"
EOF
printf '#!/bin/bash\nexit 0\n' > "$scratch/products/Ararat"
printf '#!/bin/bash\necho "fixture reached Sparkle copy" >&2\nexit 1\n' > "$scratch/bin/ditto"
chmod +x "$scratch/bin/"* "$scratch/products/Ararat"
export PATH="$scratch/bin:$PATH"

expect_failure() {
  if /bin/bash "$bundler" "$input" "$1" > "$scratch/log" 2>&1; then
    printf 'Expected bundling to fail for %s\n' "$1" >&2
    exit 1
  fi
  diff -r --no-dereference "$scratch/original.app" "$engine"
  grep -Fq "$2" "$scratch/log" || { cat "$scratch/log" >&2; exit 1; }
}

expect_failure "$scratch/output" 'fixture reached Sparkle copy'
[[ ! -e "$scratch/output/Ararat.app" && ! -L "$scratch/output/Ararat.app" ]]

ln -s "$engine" "$scratch/engine-alias"
expect_failure "$scratch/engine-alias/subdir/output" 'output directory is inside the engine'

mkdir "$scratch/cwd"
touch "$scratch/regular-file"
(
  cd -- "$scratch/cwd"
  expect_failure "$scratch/regular-file/output" 'cannot create output directory'
  [[ -z "$(ls -A)" ]]
)

ln -s "$engine/Contents/MacOS/Chromium" "$engine/Contents/escape"
ln -s "$engine/Contents/MacOS/Chromium" "$scratch/original.app/Contents/escape"
expect_failure "$scratch/output" 'symlink escapes the staged bundle'
rm -- "$engine/Contents/escape" "$scratch/original.app/Contents/escape"

touch "$scratch/output/escape-target"
ln -s ../../../escape-target "$engine/Contents/escape"
ln -s ../../../escape-target "$scratch/original.app/Contents/escape"
expect_failure "$scratch/output" 'symlink escapes the staged bundle'

rm -- "$engine/Contents/escape"
repo="$scratch/repo"
mkdir -p "$repo/macos/scripts" "$repo/macos/.build/artifacts/sparkle/Sparkle" "$repo/engine/scripts"
scripts="$(dirname -- "$bundler")"
cp -- "$bundler" "$repo/macos/scripts/bundle-app.sh"
cp -- "$scripts/release-version.sh" "$scripts/sign-bundle.sh" "$repo/macos/scripts/"
ln -s "$scripts/../Resources" "$repo/macos/Resources"
ln -s "$scripts/../../LICENSE" "$repo/LICENSE"
ln -s "$scripts/../../third_party" "$repo/third_party"
touch "$repo/macos/.build/artifacts/sparkle/Sparkle/LICENSE"
printf 'exit 0\n' > "$repo/engine/scripts/series-check"
printf 'exit 0\n' > "$repo/engine/scripts/corresponding-source"
printf '#!/bin/bash\n[[ "$3" == status ]]\n' > "$scratch/bin/git"
printf '#!/bin/bash\nexec cp -R -- "$1" "$2"\n' > "$scratch/bin/ditto"
chmod +x "$scratch/bin/git"
bundler="$repo/macos/scripts/bundle-app.sh"

fw="$engine/Contents/Frameworks/Chromium Framework.framework"
sparkle="$scratch/products/Sparkle.framework"
mkdir -p "$fw/Versions/1/Libraries" "$engine/Contents/Resources" \
  "$sparkle/Versions/1/Updater.app" "$sparkle/Versions/1/XPCServices/Downloader.xpc"
ln -s 1 "$fw/Versions/Current"
ln -s 1 "$sparkle/Versions/Current"
touch "$fw/Versions/1/Chromium Framework" "$fw/Versions/1/Libraries/libfixture.dylib" \
  "$sparkle/Versions/1/Autoupdate"
for helper in 'Chromium Helper (GPU).app' 'Chromium Helper (Renderer).app'; do
  mkdir -p "$fw/Versions/1/Helpers/$helper/Contents"
  plutil -create xml1 "$fw/Versions/1/Helpers/$helper/Contents/Info.plist"
done
cp -- /usr/bin/true "$fw/Versions/1/Helpers/chrome_crashpad_handler"
plist="$engine/Contents/Info.plist"
plutil -create xml1 "$plist"
for key in CFBundleExecutable CFBundleName CFBundleDisplayName CFBundleIdentifier CFBundleIconName CFBundleShortVersionString CFBundleVersion; do
  plutil -insert "$key" -string 1 "$plist"
done
plutil -insert CFBundleURLTypes -json '[{}, {}, {"CFBundleURLSchemes":["chromium"]}]' "$plist"

expect_signatures() {
  diff -u - "$STUB_SIGNED" <<EOF
libfixture.dylib
chrome_crashpad_handler
Chromium Helper (GPU).app
Chromium Helper (Renderer).app
Chromium Framework.framework
Downloader.xpc
Autoupdate
Updater.app
Sparkle.framework
$1.app
verified $1.app
EOF
  if [[ "${2:-}" == release ]]; then
    sed '$d' "$STUB_SIGNED" | diff -u - "$STUB_LEAVES"
  else
    [[ ! -s "$STUB_LEAVES" ]]
  fi
  : > "$STUB_SIGNED"
  : > "$STUB_LEAVES"
}

expect_release_failure() {
  if /bin/bash "$bundler" --release "$input" "$scratch/release" > "$scratch/log" 2>&1; then
    printf 'Expected release to fail with %s\n' "$1" >&2
    exit 1
  fi
  grep -Fq -- "$1" "$scratch/log" || { cat "$scratch/log" >&2; exit 1; }
  [[ ! -e "$scratch/release" && ! -s "$STUB_SIGNED" ]]
}

default_hash=0000000000000000000000000000000000000001
override_hash=0000000000000000000000000000000000000002
export ARARAT_VERSION=1.2.3 ARARAT_BUILD_VERSION=123
printf '  1) %s "Ararat Release Signing old"\n     1 valid identities found\n' "$default_hash" > "$STUB_IDENTITIES"
expect_release_failure 'release signing identity not found: Ararat Release Signing'
ARARAT_RELEASE_IDENTITY=- expect_release_failure '--release requires a signing identity'
printf '  1) %s "Ararat Release Signing"\n  2) %s "Ararat Release Signing"\n     2 valid identities found\n' \
  "$default_hash" "$override_hash" > "$STUB_IDENTITIES"
expect_release_failure 'ambiguous release signing identity: Ararat Release Signing'

cat > "$STUB_IDENTITIES" <<EOF
Policy: Code Signing
  Matching identities
  1) $default_hash "Ararat Release Signing" (CSSMERR_TP_NOT_TRUSTED)
  2) $override_hash "Fixture Release Signing"
     2 identities found
  Valid identities only
  1) $override_hash "Fixture Release Signing"
     1 valid identities found
EOF
STUB_CERTIFICATE="$default_hash" /bin/bash "$bundler" --release "$input" "$scratch/release"
expect_signatures Ararat release

if STUB_CERTIFICATE="$default_hash" STUB_WRONG_LEAF=Downloader.xpc \
  /bin/bash "$bundler" --release "$input" "$scratch/rejected" > "$scratch/log" 2>&1; then
  echo 'Expected release to reject a nested signature from a different certificate' >&2
  exit 1
fi
grep -Eq 'release signature does not match Ararat Release Signing: .*Downloader\.xpc$' "$scratch/log"
[[ ! -e "$scratch/rejected/Ararat.app" ]]
: > "$STUB_SIGNED"
: > "$STUB_LEAVES"

keychain="$scratch/fixture keychain"
ARARAT_RELEASE_IDENTITY='Fixture Release Signing' ARARAT_SIGNING_KEYCHAIN="$keychain" \
  STUB_KEYCHAIN="$keychain" STUB_CERTIFICATE="$override_hash" ARARAT_VERSION=1.2.3-preview.1 \
  /bin/bash "$bundler" --release "$input" "$scratch/release"
expect_signatures 'Ararat Preview' release
grep -Fxq "find-identity -p codesigning $keychain" "$STUB_LOOKUPS"

: > "$STUB_LOOKUPS"
ARARAT_RELEASE_IDENTITY='Fixture Release Signing' ARARAT_SIGNING_KEYCHAIN="$keychain" \
  /bin/bash "$bundler" "$input" "$scratch/output"
expect_signatures Ararat
[[ ! -s "$STUB_LOOKUPS" ]]
