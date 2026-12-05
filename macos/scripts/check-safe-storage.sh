#!/bin/bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 || ! -x "$1" || ${2:-} != "" && ${2:-} != --alert ]]; then
  echo "usage: $0 <app executable> [--alert]" >&2
  exit 2
fi

app=$1
scratch=$(mktemp -d "${TMPDIR:-/tmp}/ararat-safe-storage.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
scratch=$(cd -- "$scratch" && pwd -P)
export TMPDIR="${scratch%/*}"
args=("--user-data-dir=$scratch/profile" "--ararat-db=$scratch/workspace.sqlite" --use-mock-keychain)
"$app" "${args[@]}" --ararat-check=safe-storage-seed

profile="$scratch/profile/Default"
cookies="$profile/Network/Cookies"
[[ -f "$cookies" ]] || cookies="$profile/Cookies"
logins="$profile/Login Data"
cookie_ciphertext() {
  sqlite3 -readonly "$cookies" "SELECT hex(encrypted_value) FROM cookies WHERE host_key = 'safe-storage-check.invalid' AND name = 'ararat-safe-storage' AND length(encrypted_value) > 0 AND value = '';"
}
password_ciphertext() {
  sqlite3 -readonly "$logins" "SELECT hex(password_value) FROM logins WHERE signon_realm = 'https://safe-storage-check.invalid/' AND length(password_value) > 0;"
}
cookie_before=$(cookie_ciphertext)
password_before=$(password_ciphertext)
[[ -n "$cookie_before" && -n "$password_before" ]] || { echo "Encrypted fixtures are missing" >&2; exit 1; }

status=0
"$app" "${args[@]}" --ararat-check=safe-storage-denied || status=$?
[[ $status -eq 44 ]] || { echo "Expected Safe Storage startup to stop, got exit $status" >&2; exit 1; }
[[ $(cookie_ciphertext) == "$cookie_before" && $(password_ciphertext) == "$password_before" ]] || {
  echo "The denied launch changed a fixture row" >&2
  exit 1
}

"$app" "${args[@]}" --ararat-check=safe-storage-verify
if [[ ${2:-} == --alert ]]; then
  "$app" "${args[@]}" --ararat-check=safe-storage-denied --ararat-safe-storage-show-alert
fi
