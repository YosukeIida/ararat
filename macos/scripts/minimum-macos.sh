#!/bin/bash
set -euo pipefail

package="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
swift package --package-path "$package" dump-package | /usr/bin/ruby -rjson -e '
  platform = JSON.parse(STDIN.read).fetch("platforms").find { |p| p["platformName"] == "macos" }
  abort "Expected a macOS deployment target in Package.swift" unless platform && platform["version"] =~ /\A\d+\.\d+(\.\d+)?\z/
  puts platform["version"]
'
