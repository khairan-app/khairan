#!/bin/sh
# Builds the Apple Watch's app and puts it in the iPhone's, called by the last step of the iPhone's project: in every app for a
# real iPhone; in a simulator's, with KHAIRAN_WATCH=1 only, given to xcodebuild (Tauri does not pass it on): nobody has both simulators.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
app="${TARGET_BUILD_DIR:?}/${WRAPPER_NAME:?}"
rm -rf "$app/Watch"
case "${PLATFORM_NAME:?}" in
  iphoneos) sdk=watchos ;;
  *) if [ "${KHAIRAN_WATCH:-}" = 1 ]; then sdk=watchsimulator; else exit 0; fi ;;
esac
plist="${TARGET_BUILD_DIR}/${INFOPLIST_PATH:?}"
of() { /usr/libexec/PlistBuddy -c "Print $1" "$plist"; }
built="${TARGET_TEMP_DIR:?}/watch"
set -- "MARKETING_VERSION=$(of CFBundleShortVersionString)" "CURRENT_PROJECT_VERSION=$(of CFBundleVersion)" "SYMROOT=$built" "OBJROOT=$built/objects"
if [ "${CODE_SIGNING_ALLOWED:-NO}" = YES ] && [ -n "${DEVELOPMENT_TEAM:-}" ]; then
  set -- "$@" -allowProvisioningUpdates "DEVELOPMENT_TEAM=$DEVELOPMENT_TEAM" "CODE_SIGN_STYLE=${CODE_SIGN_STYLE:-Automatic}"
elif [ "$sdk" = watchos ]; then
  set -- "$@" CODE_SIGNING_ALLOWED=NO
fi
# Nothing of the build around this one: its variables are the iPhone's.
env -i HOME="$HOME" PATH="$PATH" DEVELOPER_DIR="${DEVELOPER_DIR:-}" \
  xcodebuild -quiet -project "$here/KhairanWatch.xcodeproj" -target KhairanWatch -configuration "${CONFIGURATION:?}" -sdk "$sdk" "$@" build
mkdir -p "$app/Watch"
ditto "$built/$CONFIGURATION-$sdk/KhairanWatch.app" "$app/Watch/KhairanWatch.app"
