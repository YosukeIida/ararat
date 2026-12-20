#!/bin/bash
set -euo pipefail

scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
. "$scripts/release-version.sh"

parse_release_tag v0.0.1
set_release_identity
[[ "$release_version|$release_channel|$app_name|$bundle_id|$archive_name" == '0.0.1|stable|Ararat|net.iodine2.ararat|Ararat-0.0.1.zip' ]]
parse_release_tag v0.0.2-preview.12
set_release_identity
[[ "$release_version|$release_channel|$app_name|$bundle_id|$archive_name" == '0.0.2-preview.12|preview|Ararat Preview|net.iodine2.ararat.preview|Ararat-Preview-0.0.2-preview.12.zip' ]]

for tag in update-feed v1.2 v1.2.3-preview.0 v1.2.3-preview.01 v1.2.3-beta.1 1.2.3; do
  if parse_release_tag "$tag"; then
    printf 'Expected to reject %s\n' "$tag" >&2
    exit 1
  fi
done

scratch="$(mktemp -d "${TMPDIR:-/tmp}/test-release-tag.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
touch "$scratch/notary.p8"
for tag in v0.0.1 v0.0.2-preview.12; do
  if env -u ARARAT_SIGNING_IDENTITY /bin/bash "$scripts/release.sh" "$tag" --dry-run --engine "$scratch/missing.app" > "$scratch/log" 2>&1; then
    echo 'Expected release.sh to require a signing identity' >&2
    exit 1
  fi
  grep -Fq 'This build is signed with Developer ID and notarized by Apple.' "$scratch/log"
  if grep -Fq xattr "$scratch/log"; then echo "Release notes still describe ad-hoc installation" >&2; exit 1; fi
  grep -Fq 'set ARARAT_SIGNING_IDENTITY' "$scratch/log"
  if env -u ARARAT_NOTARY_KEY ARARAT_SIGNING_IDENTITY=fixture /bin/bash "$scripts/release.sh" "$tag" --dry-run --engine "$scratch/missing.app" > "$scratch/log" 2>&1; then
    echo 'Expected release.sh to require a notary key' >&2
    exit 1
  fi
  grep -Fq 'set ARARAT_NOTARY_KEY to' "$scratch/log"
  if ARARAT_SIGNING_IDENTITY=fixture ARARAT_NOTARY_KEY="$scratch/notary.p8" ARARAT_NOTARY_KEY_ID=id ARARAT_NOTARY_ISSUER=issuer \
    /bin/bash "$scripts/release.sh" "$tag" --dry-run --engine "$scratch/missing.app" > "$scratch/log" 2>&1; then
    echo 'Expected the fixture to stop before building' >&2
    exit 1
  fi
  grep -Fq 'engine app directory does not exist' "$scratch/log"
done
