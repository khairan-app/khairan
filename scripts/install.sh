#!/bin/sh
# Installs a prebuilt Khairan release, after checking that it is the published package: its
# SHA-256 is listed in the release's SHA256SUMS, signed with the release key (ssh-keygen). The
# maintainer signs on their own computer (scripts/sign-release.sh), after checking that each
# package was built by this repository's Release workflow from the matching tag.
#
#   sh install.sh            # latest release
#   sh install.sh 2.0.0      # a given version
#
# macOS (Apple Silicon): Khairan.app goes to /Applications (APP_DIR). Releases from 2.0.0 carry
# an Apple Developer ID signature and notarization ticket, which are kept as-is (macOS keeps
# permissions across updates); older unsigned releases fall back to local signing. The `khairan`
# CLI goes to ~/.local/bin (BIN_DIR).
# Debian / Ubuntu (amd64): installs the .deb with apt (asks for sudo).
#
# Needs curl and ssh-keygen (OpenSSH, present on macOS, Debian and Ubuntu); no account. Nothing
# is installed if the verification fails. Versions released before signed checksums
# (< FIRST_SIGNED) are checked with their GitHub attestation instead, which needs the GitHub CLI.
set -eu

REPO=khairan-app/khairan
# Where Sténo was published up to 1.0.1 (docs/decisions.md, D-010): looked up when REPO does not
# have the release (before the move), and where the versions released before signed checksums
# (< FIRST_SIGNED) were built and attested.
LEGACY_REPO=NakileSolutions/Steno
APP_DIR=${APP_DIR:-/Applications}
BIN_DIR=${BIN_DIR:-$HOME/.local/bin}

# Release keys: the key lines of crates/khairan-core/release-signers (a test keeps them identical).
RELEASE_SIGNERS='contact@khairan.app namespaces="git,steno-release" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMAIevH2R7H67cal0qhf8Mq2mCukK9br0G6TkfNgHbws'
# First version whose release carries SHA256SUMS.sig.
FIRST_SIGNED=0.7.1
# First version whose release assets carry the Khairan name (D-015).
FIRST_KHAIRAN=2.0.0
# Oldest glibc the prebuilt .deb runs on: the libc6 dependency in app/src-tauri/tauri.conf.json
# (a test keeps them identical), set by the system the Release workflow builds it on.
MIN_GLIBC=2.35
# Oldest macOS the app runs on (system audio capture): minimumSystemVersion in
# app/src-tauri/tauri.conf.json (a test keeps them identical).
MIN_MACOS=14.2
# Linux: how to get root for apt (the app passes `pkexec`, which asks graphically).
SUDO=${KHAIRAN_SUDO:-${STENO_SUDO:-sudo}}

say() { printf '%s\n' "$*"; }
fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }

command -v curl >/dev/null || fail "curl is missing."
command -v ssh-keygen >/dev/null || fail "ssh-keygen is needed to verify the download.
  Debian / Ubuntu: sudo apt install openssh-client"

# sha256 FILE: the file's SHA-256 in hexadecimal.
if command -v sha256sum >/dev/null; then
  sha256() { sha256sum "$1" | awk '{print $1}'; }
else
  sha256() { shasum -a 256 "$1" | awk '{print $1}'; }
fi

# older A B: version A (X.Y.Z) is older than B.
older() {
  a1=${1%%.*}; a=${1#*.}; a2=${a%%.*}; a3=${a#*.}
  b1=${2%%.*}; b=${2#*.}; b2=${b%%.*}; b3=${b#*.}
  [ "$a1" -lt "$b1" ] && return 0; [ "$a1" -gt "$b1" ] && return 1
  [ "$a2" -lt "$b2" ] && return 0; [ "$a2" -gt "$b2" ] && return 1
  [ "$a3" -lt "$b3" ]
}

# glibc_version: the system's glibc version (X.Y), empty when unknown (not a glibc system).
glibc_version() {
  v=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}') || v=
  [ -n "$v" ] || v=$(ldd --version 2>/dev/null | awk 'NR == 1 {print $NF}') || v=
  printf '%s\n' "$v" | grep -Eo '^[0-9]+\.[0-9]+' || true
}

# macos_version: this Mac's macOS version (X.Y), empty when unknown.
macos_version() {
  sw_vers -productVersion 2>/dev/null | grep -Eo '^[0-9]+(\.[0-9]+)?' | awk -F. '{print $1 "." ($2 + 0)}' || true
}

# remove_steno_app DIR (macOS; the same function as in scripts/remove-steno-app.sh): removes
# DIR/Steno.app when it is Sténo 1.x's app and is not running (it is never quit).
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

# install_cli APP CLI DIR (macOS): makes DIR/khairan the CLI inside APP, so that it follows the app
# however it is updated next (this script, the .dmg, Homebrew). Releases before 2.0.0 have none
# there: theirs, CLI, is copied.
install_cli() {
  if [ -f "${1}/Contents/MacOS/khairan" ]; then
    ln -sfn "${1}/Contents/MacOS/khairan" "${3}/khairan"
  else
    install -m 755 "$2" "${3}/khairan"
  fi
}

# latest_of REPO: the version of its latest release, empty when it has none. The page of the latest release leads to that
# of its tag. GitHub's API gives it too, but to sixty requests an hour from one address, that of a whole company.
latest_of() {
  curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${1}/releases/latest" 2>/dev/null \
    | sed -n 's|.*/releases/tag/v\([^/]*\)$|\1|p'
}

# Version: argument, otherwise the latest published release.
VERSION=${1:-}
if [ -z "$VERSION" ]; then
  for R in "$REPO" "$LEGACY_REPO"; do
    VERSION=$(latest_of "$R")
    [ -z "$VERSION" ] || break
  done
  [ -n "$VERSION" ] || fail "could not find the latest release of $REPO."
fi
VERSION=${VERSION#v}
echo "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || fail "invalid version: $VERSION (expected X.Y.Z)"

OS=$(uname -s)
ARCH=$(uname -m)
case "$OS" in
  Darwin)
    [ "$ARCH" = arm64 ] || fail "prebuilt packages are for Apple Silicon Macs only; on this Mac, build from source (README)."
    # Checked before downloading: the app and its audio sidecar do not start on an older macOS.
    MACOS=$(macos_version)
    if [ -n "$MACOS" ] && older "$MACOS.0" "$MIN_MACOS.0"; then
      fail "macOS $MIN_MACOS or later is required (system audio capture), this Mac has macOS $MACOS.
  Update macOS first (System Settings, General, Software Update)."
    fi
    if older "$VERSION" "$FIRST_KHAIRAN"; then
      FILE="Steno-$VERSION-macos-arm64.tar.gz"
    else
      FILE="Khairan-$VERSION-macos-arm64.tar.gz"
    fi ;;
  Linux)
    [ "$ARCH" = x86_64 ] || fail "prebuilt packages are for amd64 only; on this machine, build from source (README)."
    command -v apt-get >/dev/null || fail "the prebuilt package is a .deb (Debian / Ubuntu); on this system, build from source (README)."
    # Checked before downloading; apt would refuse the package anyway (libc6 dependency).
    GLIBC=$(glibc_version)
    if [ -n "$GLIBC" ] && older "$GLIBC.0" "$MIN_GLIBC.0"; then
      fail "the prebuilt package needs a newer system: glibc $MIN_GLIBC or later, this one has glibc $GLIBC.
  Update the system, or build from source (README)."
    fi
    if older "$VERSION" "$FIRST_KHAIRAN"; then
      FILE="steno_${VERSION}_amd64.deb"
    else
      FILE="khairan_${VERSION}_amd64.deb"
    fi ;;
  *) fail "unsupported system: $OS" ;;
esac

# Downloads a file, and gives up on a connection that does not come (30 s) or that goes silent (under 1 kB/s for a
# minute): the update of the app runs this script, with nobody to stop it.
fetch() {
  curl --retry 3 --connect-timeout 30 --speed-limit 1000 --speed-time 60 "$@"
}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
say "Downloading Khairan ${VERSION}…"
URL=
for R in "$REPO" "$LEGACY_REPO"; do
  if fetch -fL --progress-bar -o "$TMP/$FILE" "https://github.com/$R/releases/download/v$VERSION/$FILE"; then
    URL="https://github.com/$R/releases/download/v$VERSION"
    break
  fi
  [ "$R" = "$LEGACY_REPO" ] || say "Not found in $R, trying ${LEGACY_REPO}…"
done
[ -n "$URL" ] || fail "download failed: $FILE of v$VERSION (https://github.com/$REPO/releases)"
if older "$VERSION" "$FIRST_SIGNED"; then
  # Released before signed checksums: GitHub attestation, checked with the GitHub CLI.
  command -v gh >/dev/null || fail "Sténo $VERSION predates signed releases: the GitHub CLI (gh) is needed to verify it.
  macOS: brew install gh    Debian / Ubuntu: sudo apt install gh    Or install a recent version."
  fetch -fsSL -o "$TMP/$FILE.sigstore.json" "$URL/$FILE.sigstore.json" \
    || fail "the attestation of $FILE is missing from the release: not installing."
  say "Verifying that it was built by $LEGACY_REPO's Release workflow from tag v${VERSION}…"
  gh attestation verify "$TMP/$FILE" --bundle "$TMP/$FILE.sigstore.json" --repo "$LEGACY_REPO" \
    --signer-workflow "$LEGACY_REPO/.github/workflows/release.yml" --source-ref "refs/tags/v$VERSION" >/dev/null \
    || fail "verification failed: this file does not come from the expected release. Nothing was installed."
else
  fetch -fsSL -o "$TMP/SHA256SUMS" "$URL/SHA256SUMS" \
    && fetch -fsSL -o "$TMP/SHA256SUMS.sig" "$URL/SHA256SUMS.sig" \
    || fail "the signature of v$VERSION is missing from the release: not installing."
  say "Verifying the release signature…"
  printf '%s\n' "$RELEASE_SIGNERS" > "$TMP/release-signers"
  SIGNED=0
  for P in $(printf '%s\n' "$RELEASE_SIGNERS" | awk 'NF {print $1}' | sort -u); do
    if ssh-keygen -Y verify -f "$TMP/release-signers" -I "$P" -n steno-release \
        -s "$TMP/SHA256SUMS.sig" < "$TMP/SHA256SUMS" >/dev/null 2>&1; then
      SIGNED=1
      break
    fi
  done
  [ "$SIGNED" = 1 ] || fail "verification failed: SHA256SUMS is not signed by the release key. Nothing was installed."
  # Exactly one line for this file name (it carries the version), and the same hash.
  EXPECTED=$(awk -v f="$FILE" '$2 == f {print $1}' "$TMP/SHA256SUMS")
  [ -n "$EXPECTED" ] && [ "$(printf '%s\n' "$EXPECTED" | wc -l | tr -d ' ')" = 1 ] \
    || fail "verification failed: $FILE is not listed in the signed SHA256SUMS. Nothing was installed."
  [ "$(sha256 "$TMP/$FILE")" = "$EXPECTED" ] \
    || fail "verification failed: $FILE does not match the signed SHA256SUMS. Nothing was installed."
fi
say "Verified."

if [ "$OS" = Linux ]; then
  say "Installing the package ($SUDO)…"
  $SUDO apt-get install -y "$TMP/$FILE"
  # A previous build from source (`make install`) lives in ~/.local: remove it, otherwise the
  # menu shows two Khairan and ~/.local/bin/khairan shadows the packaged CLI. Your data
  # (~/.local/share/Khairan or ~/.local/share/Steno: meetings, settings, models) is kept. Builds
  # made before the rename (Sténo 1.x) used the `steno` names.
  if [ -e "$HOME/.local/lib/khairan/khairan-app" ] || [ -e "$HOME/.local/lib/steno/steno-app" ]; then
    say "Removing the previous build from source in ~/.local (your data is kept)…"
    rm -rf "$HOME/.local/lib/khairan" "$HOME/.local/lib/steno"
    rm -f "$HOME/.local/bin/khairan" "$HOME/.local/bin/steno" "$HOME/.local/bin/khairan-app" "$HOME/.local/bin/steno-app" \
      "$HOME/.local/share/applications/khairan.desktop" "$HOME/.local/share/applications/steno.desktop"
    for s in 32x32 128x128 256x256; do
      rm -f "$HOME/.local/share/icons/hicolor/$s/apps/khairan.png" "$HOME/.local/share/icons/hicolor/$s/apps/steno.png"
    done
    # Its MIME types: the package installs its own in /usr/share/mime.
    if [ -e "$HOME/.local/share/mime/packages/khairan.xml" ] || [ -e "$HOME/.local/share/mime/packages/steno.xml" ]; then
      rm -f "$HOME/.local/share/mime/packages/khairan.xml" "$HOME/.local/share/mime/packages/steno.xml"
      command -v update-mime-database >/dev/null && update-mime-database "$HOME/.local/share/mime" || true
    fi
    command -v update-desktop-database >/dev/null && update-desktop-database -q "$HOME/.local/share/applications" || true
  fi
  # As on macOS: the speech models now (as this user, into the data folder's models), not at
  # the first meeting, which would transcribe nothing for minutes. Quick when already there.
  if older "$VERSION" "$FIRST_KHAIRAN"; then AUDIO=/usr/bin/steno-audio; else AUDIO=/usr/bin/khairan-audio; fi
  if "$AUDIO" --version >/dev/null 2>&1; then
    say "Downloading the speech models (first install only, about 700 MB, a few minutes)…"
    "$AUDIO" --prefetch-models \
      || say "Model download failed: Khairan will retry at the first meeting (or run: $AUDIO --prefetch-models)."
  fi
  say ""
  say "✅ Khairan $VERSION is installed. Launch it from your applications, then check with: khairan doctor"
  exit 0
fi

# macOS
mkdir -p "$TMP/pkg"
tar -xzf "$TMP/$FILE" -C "$TMP/pkg"
APP_SRC=""
if [ -d "$TMP/pkg/Khairan.app" ]; then
  APP_SRC="$TMP/pkg/Khairan.app"
elif [ -d "$TMP/pkg/Steno.app" ]; then
  APP_SRC="$TMP/pkg/Steno.app"
fi
CLI_SRC=""
if [ -f "$TMP/pkg/khairan" ]; then
  CLI_SRC="$TMP/pkg/khairan"
elif [ -f "$TMP/pkg/steno" ]; then
  CLI_SRC="$TMP/pkg/steno"
fi
[ -n "$APP_SRC" ] && [ -n "$CLI_SRC" ] || fail "unexpected archive content."

mkdir -p "$APP_DIR" "$BIN_DIR"
NEW="$APP_DIR/.Khairan.app.new"
rm -rf "$NEW"
cp -R "$APP_SRC" "$NEW"
# Verified above: drop the "downloaded from the Internet" flag a browser may have set.
xattr -dr com.apple.quarantine "$NEW" 2>/dev/null || true
# Releases from 2.0.0 are signed with Apple Developer ID and notarized: keep that signature
# intact (re-signing would break notarization and reset macOS permissions). Older releases fall
# back to the local signing identity (or ad hoc).
APPLE_SIGNED=0
if codesign --verify --deep --strict "$NEW" 2>/dev/null \
  && codesign -dvv "$NEW" 2>&1 | grep -q '^Authority=Developer ID Application:'; then
  APPLE_SIGNED=1
  ID="Developer ID"
else
  # The signing script of older versions imports its key with `-T /usr/bin/codesign`, which lets
  # any program of the user sign as Khairan without a prompt: never run it, sign ad hoc instead.
  if [ ! -f "$TMP/pkg/local-signing.sh" ]; then
    ID=-
  else
    if grep -q -- '-T /usr/bin/codesign' "$TMP/pkg/local-signing.sh"; then
      say "This version's signing script pre-authorizes codesign: signing ad hoc instead."
      ID=-
    else
      ID=$(sh "$TMP/pkg/local-signing.sh") || ID=-
    fi
  fi
  # Hardened runtime (another program cannot load its code into Khairan and use its permissions),
  # with the entitlements the package ships. Older packages have none: signed as before.
  if [ -f "$TMP/pkg/Khairan.entitlements" ]; then
    set -- --options runtime --entitlements "$TMP/pkg/Khairan.entitlements"
  elif [ -f "$TMP/pkg/Steno.entitlements" ]; then
    set -- --options runtime --entitlements "$TMP/pkg/Steno.entitlements"
  else
    set --
  fi
  if ! codesign --force --deep "$@" --sign "$ID" "$NEW" 2>/dev/null; then
    ID=-
    codesign --force --deep "$@" --sign - "$NEW"
  fi
fi
rm -rf "$APP_DIR/Khairan.app"
mv "$NEW" "$APP_DIR/Khairan.app"
install_cli "$(cd "$APP_DIR" && pwd)/Khairan.app" "$CLI_SRC" "$BIN_DIR"
# Sténo 1.x's name: agents whose MCP server was declared as `steno mcp` keep working until the
# skill is installed again (Settings, or `khairan skill install`).
ln -sf khairan "$BIN_DIR/steno"
# Sténo 1.x's app, replaced by Khairan.app: otherwise both stay installed, the old one still
# opens .steno files and may start at login.
remove_steno_app "$APP_DIR"

if [ "$APPLE_SIGNED" = 1 ]; then
  say "Signed with Apple Developer ID (notarized): permissions are kept across versions."
elif [ "$ID" = "-" ]; then
  say "Ad hoc signature (macOS will ask for permissions again after each update)."
else
  say "Signed with $ID: permissions are kept across versions."
fi

# Releases made before the rename (Sténo 1.x) ship it as `steno-audio`.
AUDIO="$APP_DIR/Khairan.app/Contents/MacOS/khairan-audio"
[ -e "$AUDIO" ] || AUDIO="$APP_DIR/Khairan.app/Contents/MacOS/steno-audio"
AUDIO_OK=1
if ! "$AUDIO" --version >/dev/null; then
  # When the audio sidecar refuses to run (exit 2, e.g. macOS too old), its message above says why.
  # If the system stops it instead (signature, loader), there may be no message: khairan doctor checks it.
  # A model download would fail the same way, so skip it.
  AUDIO_OK=0
else
  say "Downloading the speech models (first install only, a few minutes)…"
  "$AUDIO" --prefetch-models \
    || say "Model download failed: Khairan will retry on first use."
fi

say ""
if [ "$AUDIO_OK" = 1 ]; then
  say "✅ Khairan $VERSION is installed. CLI: $BIN_DIR/khairan (add this directory to your PATH if needed)."
  say "   Launch Khairan from $APP_DIR, then check with: khairan doctor"
else
  # Exit 0 on purpose: the app is already replaced, and the in-app updater reports any
  # non-zero exit as a failed install (updates/install.rs, run_prebuilt).
  say "⚠️  Khairan $VERSION is installed, but its audio component ($(basename "$AUDIO")) could not start: recording will not work and the speech models were not downloaded."
  say "   Check with: $BIN_DIR/khairan doctor"
fi
