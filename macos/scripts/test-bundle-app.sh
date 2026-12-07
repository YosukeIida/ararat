#!/bin/bash
set -euo pipefail

bundler="${1:-$(dirname -- "${BASH_SOURCE[0]}")/bundle-app.sh}"
bundler="$(cd -- "$(dirname -- "$bundler")" && pwd)/$(basename -- "$bundler")"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/test-bundle-app.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT

engine="$scratch/engine/Chromium.app"
input="$scratch/source/out/Ararat/Chromium.app"
mkdir -p "$engine/Contents/MacOS" "$(dirname -- "$input")" "$scratch/source/chrome/app" \
  "$scratch/bin" "$scratch/products/Sparkle.framework"
printf 'original Chromium\n' > "$engine/Contents/MacOS/Chromium"
cp -R "$engine" "$scratch/original.app"
ln -s "$engine" "$input"
for name in app-entitlements helper-renderer-entitlements helper-gpu-entitlements; do
  touch "$scratch/source/chrome/app/$name.plist"
done

cat > "$scratch/bin/swift" <<'EOF'
#!/bin/bash
printf '%s/products\n' "$(cd "$(dirname "$0")/.." && pwd -P)"
EOF
printf '#!/bin/bash\nexit 0\n' > "$scratch/products/Ararat"
printf '#!/bin/bash\necho "fixture reached Sparkle copy" >&2\nexit 1\n' > "$scratch/bin/ditto"
chmod +x "$scratch/bin/"* "$scratch/products/Ararat"

expect_failure() {
  if PATH="$scratch/bin:$PATH" /bin/bash "$bundler" "$input" "$1" > "$scratch/log" 2>&1; then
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
