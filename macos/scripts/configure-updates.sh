#!/bin/bash

validate_update_configuration() {
  case "$1" in
    https://?*|http://localhost/*|http://localhost:*) ;;
    *) printf 'Expected an HTTPS feed URL or a localhost HTTP test feed\n' >&2; return 1 ;;
  esac
  if [[ ! "${ARARAT_ED_PUBLIC_KEY:-}" =~ ^[A-Za-z0-9+/]{43}=$ ]]; then
    printf 'Expected a Base64-encoded EdDSA public key\n' >&2
    return 1
  fi
}

configure_updates() {
  local plist="$1"
  plutil -insert SUFeedURL -string "$2" "$plist"
  plutil -insert SUPublicEDKey -string "$ARARAT_ED_PUBLIC_KEY" "$plist"
  plutil -replace SUVerifyUpdateBeforeExtraction -bool true "$plist"
  plutil -replace SURequireSignedFeed -bool true "$plist"
  plutil -replace SUSignedFeedFailureExpirationInterval -integer 0 "$plist"
}

check_release_keys() {
  [[ -n "${ARARAT_ED_PUBLIC_KEY:-}" ]] || die "set ARARAT_ED_PUBLIC_KEY"
  validate_update_configuration "$1" || exit 1
  [[ "${2:-0}" != 1 ]] || return 0
  [[ -f "${ARARAT_ED_KEY_FILE:-}" && -r "$ARARAT_ED_KEY_FILE" ]] ||
    die "set ARARAT_ED_KEY_FILE to a readable private key file outside the repository"
  [[ "$ARARAT_ED_KEY_FILE" == /* ]] || ARARAT_ED_KEY_FILE="$PWD/$ARARAT_ED_KEY_FILE"
  git -C "${BASH_SOURCE[0]%/*}/../.." worktree list --porcelain -z | swift -e '
import CryptoKit
import Foundation

let file = URL(fileURLWithPath: CommandLine.arguments[1]).resolvingSymlinksInPath()
guard let list = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8) else { exit(1) }
let roots = list.split(separator: "\0").filter { $0.hasPrefix("worktree ") }
guard !roots.isEmpty else { exit(1) }
for root in roots {
    let path = String(root.dropFirst("worktree ".count))
    let tree = URL(fileURLWithPath: path).resolvingSymlinksInPath()
    guard path.hasPrefix("/"), !file.path.hasPrefix(tree.path + "/") else { exit(1) }
}
guard let encoded = try? String(contentsOf: file, encoding: .utf8),
      let seed = Data(base64Encoded: encoded.trimmingCharacters(in: .whitespacesAndNewlines)),
      seed.count == 32,
      let key = try? Curve25519.Signing.PrivateKey(rawRepresentation: seed),
      key.publicKey.rawRepresentation.base64EncodedString() == ProcessInfo.processInfo.environment["ARARAT_ED_PUBLIC_KEY"]
else { exit(1) }
' "$ARARAT_ED_KEY_FILE" || die "expected an external Ed25519 seed matching ARARAT_ED_PUBLIC_KEY"
}
