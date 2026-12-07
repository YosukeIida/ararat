#!/bin/bash
set -euo pipefail

if [[ $# != 2 || ! -r "$1" || ! "$2" =~ ^[[:alnum:].-]+$ ]]; then
  printf 'Usage: %s <guest usernoted log> <test app bundle identifier>\n' "${0##*/}" >&2
  exit 2
fi

/usr/bin/awk -v expected="$2" '
  /usernoted\[/ && /Added request <NotificationRecord app:"com.apple.notificationcenter.askpermissions"/ && /category:"permission"/ {
    if (!match($0, /req:"[^"]+"/)) next
    id = substr($0, RSTART + 5, RLENGTH - 6)
    if (id == expected || index(id, expected ".") == 1) {
      print id
      if (id == expected) app++
      else helpers++
    }
  }
  END {
    if (app != 1 || helpers != 0) {
      printf "Expected one app notification permission request and no helper requests. Got %d app and %d helper requests.\n", app, helpers > "/dev/stderr"
      exit 1
    }
  }
' "$1"
