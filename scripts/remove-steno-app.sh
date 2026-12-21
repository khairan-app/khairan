#!/bin/sh
# macOS: removes Sténo 1.x's app, which Khairan.app replaces (D-015), from an applications folder:
#
#   scripts/remove-steno-app.sh /Applications
#
# Run by `make install` after installing Khairan.app. DIR/Steno.app is removed only when its bundle
# identifier is Sténo's (app.getsteno.steno) and it is not running: a running Sténo is never quit
# (it may be recording a meeting), it is left in place with a message. Nothing else is ever
# removed; your data stays where it is (Khairan reads it).
# scripts/install.sh carries the same function (a test keeps them identical): it is downloaded on
# its own, without this file.
set -eu

# remove_steno_app DIR: removes DIR/Steno.app when it is Sténo 1.x's app and is not running
# (it is never quit).
remove_steno_app() {
  OLD_APP="${1}/Steno.app"
  [ -d "$OLD_APP" ] || return 0
  OLD_ID=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "${OLD_APP}/Contents/Info.plist" 2>/dev/null) || OLD_ID=""
  if [ "$OLD_ID" != app.getsteno.steno ]; then
    printf '%s\n' "${OLD_APP} is not Sténo 1.x (bundle identifier: ${OLD_ID:-none}): left as it is."
    return 0
  fi
  # Never quit it: it may be recording a meeting, and a quit sent from outside skips its
  # "meeting in progress" question.
  if pgrep -f "${OLD_APP}/Contents/MacOS/" >/dev/null 2>&1; then
    printf '%s\n' "Sténo 1.x is running, so ${OLD_APP} was left in place. Khairan replaces it: quit Sténo, then delete ${OLD_APP} (or run this installer again)."
    return 0
  fi
  rm -rf "$OLD_APP"
  printf '%s\n' "Removed Sténo 1.x (${OLD_APP}): Khairan replaces it, and your data is kept."
}

[ $# -eq 1 ] || { printf '%s\n' "usage: scripts/remove-steno-app.sh APP_DIR" >&2; exit 2; }
remove_steno_app "$1"
