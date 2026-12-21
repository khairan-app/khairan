#!/bin/sh
# macOS: removes Sténo 1.x's app, which Khairan.app replaces (D-015), from an applications folder:
#
#   scripts/remove-steno-app.sh /Applications
#
# Run by `make install` after installing Khairan.app. DIR/Steno.app is removed only when its bundle
# identifier is Sténo's (app.getsteno.steno), after quitting it if it runs; Khairan is then started
# in its place. Nothing else is ever removed; your data stays where it is (Khairan reads it).
# scripts/install.sh carries the same function (a test keeps them identical): it is downloaded on
# its own, without this file.
set -eu

# remove_steno_app DIR: removes DIR/Steno.app when it is Sténo 1.x's app, quitting it first.
# Sets STENO_QUIT=1 when it quit a running Sténo.
remove_steno_app() {
  STENO_QUIT=0
  OLD_APP="${1}/Steno.app"
  [ -d "$OLD_APP" ] || return 0
  OLD_ID=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "${OLD_APP}/Contents/Info.plist" 2>/dev/null) || OLD_ID=""
  if [ "$OLD_ID" != app.getsteno.steno ]; then
    printf '%s\n' "${OLD_APP} is not Sténo 1.x (bundle identifier: ${OLD_ID:-none}): left as it is."
    return 0
  fi
  if pgrep -f "${OLD_APP}/Contents/MacOS/" >/dev/null 2>&1; then
    printf '%s\n' "Quitting Sténo 1.x (${OLD_APP}), which Khairan replaces…"
    osascript -e 'tell application id "app.getsteno.steno" to quit' >/dev/null 2>&1 || true
    WAITED=0
    while pgrep -f "${OLD_APP}/Contents/MacOS/" >/dev/null 2>&1 && [ "$WAITED" -lt 30 ]; do
      sleep 1
      WAITED=$((WAITED + 1))
    done
    if pgrep -f "${OLD_APP}/Contents/MacOS/" >/dev/null 2>&1; then
      printf '%s\n' "Sténo 1.x is still running: quit it, then delete ${OLD_APP} (Khairan replaces it)."
      return 0
    fi
    STENO_QUIT=1
  fi
  rm -rf "$OLD_APP"
  printf '%s\n' "Removed Sténo 1.x (${OLD_APP}): Khairan replaces it, and your data is kept."
}

[ $# -eq 1 ] || { printf '%s\n' "usage: scripts/remove-steno-app.sh APP_DIR" >&2; exit 2; }
remove_steno_app "$1"
if [ "$STENO_QUIT" = 1 ] && [ -d "${1}/Khairan.app" ]; then
  printf '%s\n' "Starting Khairan in its place."
  open "${1}/Khairan.app" || true
fi
