#!/bin/sh
# Signs a Khairan release drafted by the Release workflow, then publishes it. Run it on the
# maintainer's computer, from a clone of the repository: neither the SSH release key nor the
# Apple Developer ID certificate ever goes to GitHub.
#
#   scripts/sign-release.sh 2.0.0                 # SSH key: git user.signingkey; auto-detects Developer ID on macOS
#   scripts/sign-release.sh 2.0.0 --key ~/.ssh/khairan_release.pub
#   scripts/sign-release.sh 2.0.0 --apple-identity "Developer ID Application: … (TEAMID)" --notary-profile khairan-notary
#   scripts/sign-release.sh 2.0.0 --skip-apple-sign   # SSH checksums only (tests / non-macOS)
#   scripts/sign-release.sh 2.0.0 --yes           # publish without asking
#   scripts/sign-release.sh --local [--out dir] [--app Khairan.app] [--allow-dirty]
#                                                 # macOS: a signed, notarized .dmg of this checkout
#
# Steps (nothing is uploaded until every check passes):
#   1. the tag vX.Y.Z is signed by a key from crates/khairan-core/release-signers (read from main);
#   2. the release is still a draft and holds the packages and their attestations (and the
#      Windows installer's, when the draft has it: repository variable WINDOWS_RELEASE);
#   3. each package was built by .github/workflows/release.yml from this tag (attestation: the
#      bundle on the draft, or GitHub's copy when it is gone). A run after an earlier one signs
#      again from the attested macOS archive (kept in .git/khairan-release/, or the workflow's);
#   4. on macOS (unless --skip-apple-sign): extracts Khairan.app and the khairan CLI from the
#      attested macOS archive, signs binaries inside-out with Developer ID Application
#      (--timestamp --options runtime), the copy of the CLI inside the app
#      (Khairan.app/Contents/MacOS/khairan, added from the standalone one when the archive
#      predates it) included, notarizes and staples Khairan.app, repackages
#      Khairan-X.Y.Z-macos-arm64.tar.gz, and builds, signs, notarizes and staples
#      Khairan-X.Y.Z-macos-arm64.dmg (Khairan.app only: the CLI is the one inside it), whose window
#      (packaging/macos/dmg, from the tag) shows where to drag it;
#   5. SHA256SUMS lists the packages (including the .dmg when built) and install.sh (and
#      install.ps1 with the Windows installer), taken from the signed tag (not from main or the
#      working tree), signed with `ssh-keygen -Y sign -n steno-release`; the signature is checked
#      against release-signers, and against the keys that install.sh (and install.ps1) carry,
#      before upload;
#   6. the signed macOS archives (when Apple-signed), install.sh (install.ps1), SHA256SUMS and
#      SHA256SUMS.sig go on the draft, then the release is published (and becomes immutable).
#
# The SSH key can be a private key file, or a public key whose private half is in the SSH agent
# (hardware key, Secretive, 1Password…). Needs gh (signed in), git, ssh-keygen, shasum or
# sha256sum; plus codesign, xcrun (notarytool, stapler), hdiutil, ditto and spctl on macOS when
# Apple-signing.
#
# --local (macOS, before tagging: RELEASING.md, "Testing the .dmg before a release") runs step 4's
# Apple steps, the same functions, on the working tree: builds the app and the CLI as release.yml
# does (`make app cli`, same layout; or takes the Khairan.app given with --app), signs, notarizes,
# staples and checks it, then writes Khairan-X.Y.Z-local-<commit>-macos-arm64.dmg to dist/ (or
# --out). It touches no GitHub release, tag, SSH key or SHA256SUMS, and refuses a working tree with
# uncommitted changes unless --allow-dirty (the name then ends in -dirty).
set -eu

REPO=khairan-app/khairan
NAMESPACE=steno-release

say() { printf '%s\n' "$*"; }
fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }

# What the macOS release archive holds (release.yml, Package): the Developer-ID-signed archive is
# packed again with the same files, and --local stages the same layout.
MACOS_ARCHIVE_FILES="Khairan.app khairan local-signing.sh Khairan.entitlements LICENSE NOTICE.md"

# --- Apple steps, shared by a release (step 4) and --local. ---

apple_tools() {
  for tool in codesign xcrun hdiutil ditto spctl tar; do
    command -v "$tool" >/dev/null || fail "$tool is missing (required for macOS signing & notarization; or pass --skip-apple-sign)."
  done
}

# Sets APPLE_ID (and APPLE_LABEL) to the one Developer ID Application certificate of the keychain.
pick_apple_identity() {
  # One line per keychain that holds an identity (`  1) <SHA-1> "Developer ID Application: …"`):
  # the same certificate in the login and System keychains is listed twice, with the same
  # SHA-1. One hash is one certificate; codesign then gets the hash, which the name of two
  # different certificates could not make unambiguous.
  IDS=$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -n 's/^ *[0-9][0-9]*) \([0-9A-Fa-f]\{40\}\) "\(Developer ID Application: [^"]*\)".*/\1 \2/p' \
    | awk '!seen[toupper($1)]++' || true)
  COUNT=$(printf '%s\n' "$IDS" | awk 'NF' | wc -l | tr -d ' ')
  if [ "$COUNT" = 1 ]; then
    APPLE_ID=$(printf '%s\n' "$IDS" | awk 'NF {print $1; exit}')
    APPLE_LABEL="$(printf '%s\n' "$IDS" | awk 'NF {sub(/^[^ ]* /, ""); print; exit}') ($APPLE_ID)"
  elif [ "$COUNT" = 0 ]; then
    fail "no \"Developer ID Application\" certificate found in your keychain.
  Create one in Apple Developer → Certificates (Developer ID Application), import it into Keychain Access,
  or pass --apple-identity <name> (or --skip-apple-sign to skip Apple signing)."
  else
    fail "multiple \"Developer ID Application\" certificates found: pass --apple-identity <SHA-1 hash or name>.
$(printf '%s\n' "$IDS" | sed 's/^/  /')"
  fi
}

# sign_and_notarize_macos DIR: DIR holds the macOS archive's content ($MACOS_ARCHIVE_FILES). Signs
# its binaries inside-out with $APPLE_ID, notarizes Khairan.app and the CLI ($NOTARY_PROFILE),
# staples Khairan.app and checks it with Gatekeeper. Works in $TMP.
sign_and_notarize_macos() {
  say ""
  say "Signing and notarizing macOS binaries with \"$APPLE_LABEL\" (profile: $NOTARY_PROFILE)…"
  APP="$1/Khairan.app"
  CLI="$1/khairan"
  ENT="$1/Khairan.entitlements"
  [ -d "$APP" ] && [ -f "$CLI" ] && [ -f "$ENT" ] \
    || fail "unexpected macOS archive content (expected Khairan.app, khairan, Khairan.entitlements)."
  # The CLI inside the app: the .dmg ships nothing else, and the app finds it next to itself.
  # The Release workflow puts it there; an archive built before that gets the standalone copy.
  BUNDLED_CLI="$APP/Contents/MacOS/khairan"
  if [ ! -f "$BUNDLED_CLI" ]; then
    say "Adding the khairan CLI to Khairan.app/Contents/MacOS (the archive predates it)."
    cp "$CLI" "$BUNDLED_CLI"
    chmod 755 "$BUNDLED_CLI"
  fi

  # Inside-out signing (never --deep on notarized apps): dynamic libraries/frameworks first,
  # then helper executables in Contents/MacOS (the CLI's copy included: signed like the
  # standalone CLI, without the app's entitlements), then the app bundle, then the standalone CLI.
  if [ -d "$APP/Contents/Frameworks" ]; then
    find "$APP/Contents/Frameworks" \( -name '*.dylib' -o -name '*.so' -o -name '*.framework' \) -maxdepth 3 | while IFS= read -r lib; do
      codesign --force --timestamp --options runtime --sign "$APPLE_ID" "$lib"
    done
  fi
  MAIN_EXE=$(/usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$APP/Contents/Info.plist" 2>/dev/null || echo "khairan-app")
  for bin in "$APP/Contents/MacOS/"*; do
    [ -f "$bin" ] || continue
    [ "$(basename "$bin")" = "$MAIN_EXE" ] && continue
    if [ "$bin" = "$BUNDLED_CLI" ]; then
      codesign --force --timestamp --options runtime --sign "$APPLE_ID" "$bin"
    else
      codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$APPLE_ID" "$bin"
    fi
  done
  codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$APPLE_ID" "$APP"
  codesign --force --timestamp --options runtime --sign "$APPLE_ID" "$CLI"

  codesign --verify --deep --strict --verbose=2 "$APP"
  codesign --verify --strict --verbose=2 "$BUNDLED_CLI"
  codesign --verify --strict --verbose=2 "$CLI"
  say "Developer ID signature OK."

  # Notarize Khairan.app + khairan CLI together in one zip, then staple Khairan.app.
  say "Submitting Khairan.app and khairan CLI to Apple notarization…"
  ditto -c -k --keepParent "$APP" "$TMP/notarize-app.zip"
  # Also include the standalone CLI in the submission archive so Gatekeeper trusts it too.
  mkdir -p "$TMP/notarize-stage"
  cp -R "$APP" "$TMP/notarize-stage/"
  cp "$CLI" "$TMP/notarize-stage/"
  rm -f "$TMP/notarize-app.zip"
  ditto -c -k "$TMP/notarize-stage" "$TMP/notarize-app.zip"
  xcrun notarytool submit "$TMP/notarize-app.zip" --keychain-profile "$NOTARY_PROFILE" --wait \
    || fail "Apple notarization of Khairan.app failed."
  xcrun stapler staple "$APP" || fail "stapling Khairan.app failed."
  spctl --assess --type execute --verbose=2 "$APP" || fail "Gatekeeper assessment of Khairan.app failed."
  say "Khairan.app notarized and stapled."
}

# What the Finder shows of the .dmg, made by scripts/dmg-window.py.
DMG_WINDOW=packaging/macos/dmg

# build_notarized_dmg DIR DMG WINDOW: the drag-and-drop .dmg of DIR's Khairan.app, signed, notarized
# and stapled. WINDOW holds the files of $DMG_WINDOW. The license and the notices are inside the app.
build_notarized_dmg() {
  say "Building and notarizing $(basename "$2")…"
  mkdir -p "$TMP/dmg-stage"
  cp -R "$1/Khairan.app" "$TMP/dmg-stage/"
  ln -s /Applications "$TMP/dmg-stage/Applications"
  cp "$3/background.tiff" "$TMP/dmg-stage/.background.tiff"
  cp "$3/DS_Store" "$TMP/dmg-stage/.DS_Store"
  # The Finder finds the picture by the name of the volume: the same for every version.
  hdiutil create -volname Khairan -srcfolder "$TMP/dmg-stage" -ov -format UDZO "$2" >/dev/null
  codesign --force --timestamp --sign "$APPLE_ID" "$2"
  xcrun notarytool submit "$2" --keychain-profile "$NOTARY_PROFILE" --wait \
    || fail "Apple notarization of $(basename "$2") failed."
  xcrun stapler staple "$2" || fail "stapling $(basename "$2") failed."
  xcrun stapler validate "$2" || fail "stapler validation of $(basename "$2") failed."
  say "Notarized and stapled: $(basename "$2")"
}

VERSION=""
KEY=${KHAIRAN_RELEASE_KEY:-${STENO_RELEASE_KEY:-}}
APPLE_ID=${KHAIRAN_APPLE_SIGNING_IDENTITY:-}
APPLE_LABEL=""
NOTARY_PROFILE=${KHAIRAN_NOTARY_PROFILE:-khairan-notary}
SKIP_APPLE=0
YES=0
LOCAL=0
LOCAL_OUT=""
LOCAL_APP=""
ALLOW_DIRTY=0
RELEASE_ONLY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --key) [ $# -ge 2 ] || fail "--key needs a path"; KEY=$2; RELEASE_ONLY=$1; shift 2 ;;
    --apple-identity) [ $# -ge 2 ] || fail "--apple-identity needs an identity name or hash"; APPLE_ID=$2; shift 2 ;;
    --notary-profile) [ $# -ge 2 ] || fail "--notary-profile needs a keychain profile name"; NOTARY_PROFILE=$2; shift 2 ;;
    --skip-apple-sign) SKIP_APPLE=1; RELEASE_ONLY=$1; shift ;;
    --yes) YES=1; RELEASE_ONLY=$1; shift ;;
    --local) LOCAL=1; shift ;;
    --out) [ $# -ge 2 ] || fail "--out needs a folder"; LOCAL_OUT=$2; shift 2 ;;
    --app) [ $# -ge 2 ] || fail "--app needs the path of a Khairan.app"; LOCAL_APP=$2; shift 2 ;;
    --allow-dirty) ALLOW_DIRTY=1; shift ;;
    -h|--help) awk 'NR > 1 && !/^#/ { exit } NR > 1 { sub(/^# ?/, ""); print }' "$0"; exit 0 ;;
    -*) fail "unknown option: $1" ;;
    *) [ -z "$VERSION" ] || fail "one version only"; VERSION=${1#v}; RELEASE_ONLY=$1; shift ;;
  esac
done

# --local: a Developer-ID-signed, notarized and stapled .dmg of the working tree, made with the
# release's own Apple steps (the functions above), for the maintainer to try before tagging.
# Nothing goes to GitHub: no draft, no tag, no SSH signature, no SHA256SUMS.
local_dmg() {
  [ "$(uname -s)" = Darwin ] || fail "--local builds the macOS .dmg: run it on a Mac."
  START=$(pwd)
  absolute() { case "$1" in /*) printf '%s\n' "$1" ;; *) printf '%s\n' "$START/$1" ;; esac; }
  [ -z "$LOCAL_APP" ] || LOCAL_APP=$(absolute "$LOCAL_APP")
  [ -z "$LOCAL_OUT" ] || LOCAL_OUT=$(absolute "$LOCAL_OUT")
  apple_tools
  [ -n "$APPLE_ID" ] || pick_apple_identity
  [ -n "$APPLE_LABEL" ] || APPLE_LABEL=$APPLE_ID

  ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || fail "run this script from a clone of $REPO."
  cd "$ROOT"
  VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
  [ -n "$VERSION" ] || fail "no version in Cargo.toml."
  COMMIT=$(git rev-parse --short HEAD)
  if [ -n "$(git status --porcelain)" ]; then
    [ "$ALLOW_DIRTY" = 1 ] || fail "the working tree has uncommitted changes: commit or drop them, or pass --allow-dirty
  (the .dmg is then named …-local-$COMMIT-dirty-…: not exactly that commit)."
    COMMIT="$COMMIT-dirty"
  fi
  # A name no release asset can have (Khairan-X.Y.Z-macos-arm64.dmg): never mistaken for one.
  DMG="Khairan-$VERSION-local-$COMMIT-macos-arm64.dmg"
  OUT=${LOCAL_OUT:-$ROOT/dist}
  TMP=$(mktemp -d)
  trap 'rm -rf "$TMP"' EXIT

  # The layout of release.yml's Package step: the app (sidecar and local AI helper included),
  # the CLI next to it and inside it, the signing script, the entitlements and the notices.
  PKG="$TMP/macos"
  mkdir -p "$PKG"
  if [ -n "$LOCAL_APP" ]; then
    [ -d "$LOCAL_APP/Contents/MacOS" ] || fail "$LOCAL_APP is not an app bundle."
    say "Using $LOCAL_APP (not rebuilt)."
    cp -R "$LOCAL_APP" "$PKG/Khairan.app"
    # The standalone CLI: the copy inside that app, else this checkout's release build.
    # sign_and_notarize_macos puts it inside the app when the bundle lacks it.
    if [ -f "$PKG/Khairan.app/Contents/MacOS/khairan" ]; then
      cp "$PKG/Khairan.app/Contents/MacOS/khairan" "$PKG/khairan"
    elif [ -f target/release/khairan ]; then
      cp target/release/khairan "$PKG/khairan"
    else
      fail "no khairan CLI: build it (make cli), or pass a Khairan.app that holds Contents/MacOS/khairan."
    fi
  else
    say "Building the app and the CLI from the working tree (make app cli, as release.yml)…"
    make app cli
    cp -R target/release/bundle/macos/Khairan.app "$PKG/"
    cp target/release/khairan "$PKG/"
    cp target/release/khairan "$PKG/Khairan.app/Contents/MacOS/khairan"
  fi
  cp scripts/local-signing.sh "$PKG/"
  cp app/src-tauri/macos/Khairan.entitlements "$PKG/"
  cp LICENSE NOTICE.md "$PKG/"
  mkdir -p "$PKG/Khairan.app/Contents/Resources"
  cp LICENSE NOTICE.md "$PKG/Khairan.app/Contents/Resources/"
  # Ad hoc, as release.yml does: the release signs that bundle again, and so does this.
  codesign --force --deep --options runtime --entitlements "$PKG/Khairan.entitlements" --sign - "$PKG/Khairan.app"
  for f in $MACOS_ARCHIVE_FILES; do
    [ -e "$PKG/$f" ] || fail "$f is missing from the staged package (release.yml's layout changed?)."
  done

  sign_and_notarize_macos "$PKG"
  # Beyond the release's own checks: each program starts once signed with Developer ID (the
  # hardened runtime then refuses a library that neither Apple nor this team signed).
  for bin in khairan-audio khairan-llm khairan; do
    "$PKG/Khairan.app/Contents/MacOS/$bin" --version >/dev/null \
      || fail "Khairan.app/Contents/MacOS/$bin does not start once signed with Developer ID."
  done
  build_notarized_dmg "$PKG" "$TMP/$DMG" "$DMG_WINDOW"
  mkdir -p "$OUT"
  mv "$TMP/$DMG" "$OUT/$DMG"

  say ""
  say "Built: $OUT/$DMG"
  say "  SHA-256 $(shasum -a 256 "$OUT/$DMG" | awk '{print $1}')"
  say "Nothing was uploaded, tagged or signed with the release key. To test it like a download:"
  say "  xattr -w com.apple.quarantine \"0081;\$(printf %x \$(date +%s));Safari;\" \"$OUT/$DMG\""
  say "  spctl --assess --type open --context context:primary-signature --verbose=2 \"$OUT/$DMG\""
  say "  open \"$OUT/$DMG\""
  say "then drag Khairan.app to Applications and open it: macOS should only ask whether to open an app"
  say "downloaded from the Internet. Installing it replaces /Applications/Khairan.app (quit Khairan"
  say "first; your data stays); the next update or make install replaces it again."
}

if [ "$LOCAL" = 1 ]; then
  [ -z "$RELEASE_ONLY" ] || fail "$RELEASE_ONLY is for a release, not --local (which reads the version from Cargo.toml)."
  local_dmg
  exit 0
fi
[ -z "$LOCAL_OUT$LOCAL_APP" ] && [ "$ALLOW_DIRTY" = 0 ] || fail "--out, --app and --allow-dirty go with --local."
[ -n "$VERSION" ] || fail "usage: scripts/sign-release.sh X.Y.Z [--key path] [--apple-identity name] [--notary-profile profile] [--skip-apple-sign] [--yes]
       scripts/sign-release.sh --local [--out dir] [--app Khairan.app] [--allow-dirty] [--apple-identity name] [--notary-profile profile]"
echo "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || fail "invalid version: $VERSION (expected X.Y.Z)"
TAG="v$VERSION"
# main publishes no release below 2.0.0 (docs/decisions.md, D-019): the 1.x bridge (1.2.x) is
# tagged on the protected branch release/1.2 and signed with that branch's own copy of this script.
[ "${VERSION%%.*}" -ge 2 ] || fail "$TAG is below 2.0.0: main publishes no 1.x release (docs/decisions.md, D-019).
  Sign a 1.2.x bridge release with scripts/sign-release.sh from the release/1.2 branch (RELEASING.md)."

for tool in gh git ssh-keygen; do
  command -v "$tool" >/dev/null || fail "$tool is missing."
done
if command -v sha256sum >/dev/null; then
  sha256() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null; then
  sha256() { shasum -a 256 "$1" | awk '{print $1}'; }
else
  fail "sha256sum or shasum is missing."
fi
gh auth status >/dev/null 2>&1 || fail "gh is not signed in: run gh auth login."

# On macOS (or when --apple-identity is explicitly given), sign & notarize the macOS app + CLI
# and build a signed & notarized .dmg unless --skip-apple-sign was passed.
DO_APPLE=0
if [ "$SKIP_APPLE" = 0 ] && { [ "$(uname -s)" = Darwin ] || [ -n "$APPLE_ID" ]; }; then
  DO_APPLE=1
  apple_tools
  [ -n "$APPLE_ID" ] || pick_apple_identity
fi

[ -n "$APPLE_LABEL" ] || APPLE_LABEL=$APPLE_ID

ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || fail "run this script from a clone of $REPO."
cd "$ROOT"
# The attested macOS archive, kept for a later run (step 3): the draft's copy is replaced by the
# Developer-ID-signed one, which no attestation covers. Inside .git: never committed.
CACHE="$(cd "$(git rev-parse --git-common-dir)" && pwd)/khairan-release/$TAG"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# 1. Keys from main, never from the tagged commit or the working tree (same rule as the
# workflow and the app).
say "Fetching main and ${TAG}…"
git fetch --quiet --force origin "+refs/heads/main:refs/remotes/origin/main" "refs/tags/$TAG:refs/tags/$TAG" \
  || fail "could not fetch main and $TAG from origin."
git show origin/main:crates/khairan-core/release-signers > "$TMP/release-signers"
grep -v '^#' "$TMP/release-signers" | grep "namespaces=" | grep -q "$NAMESPACE" \
  || fail "crates/khairan-core/release-signers on main does not allow the \"$NAMESPACE\" namespace."
git -c gpg.format=ssh -c gpg.ssh.program=ssh-keygen \
    -c gpg.ssh.allowedSignersFile="$TMP/release-signers" -c gpg.ssh.revocationFile= \
    -c gpg.program=/usr/bin/false -c gpg.openpgp.program=/usr/bin/false -c gpg.x509.program=/usr/bin/false \
    verify-tag "refs/tags/$TAG" 2>/dev/null \
  || fail "$TAG is not signed by a release key."
git merge-base --is-ancestor "refs/tags/$TAG^{commit}" origin/main || fail "$TAG is not on main."
say "Tag $TAG: signed by a release key, on main."

# 2. Still a draft: a published release is immutable, nothing can be added to it.
DRAFT=$(gh release view "$TAG" -R "$REPO" --json isDraft --jq .isDraft 2>/dev/null) \
  || fail "no release $TAG on GitHub (has the Release workflow run?)."
[ "$DRAFT" = true ] || fail "release $TAG is already published: it cannot be signed any more. Release the next version."
MACOS_TAR="Khairan-$VERSION-macos-arm64.tar.gz"
MACOS_DMG="Khairan-$VERSION-macos-arm64.dmg"
LINUX_DEB="khairan_${VERSION}_amd64.deb"
WINDOWS_EXE="Khairan-$VERSION-windows-x64-setup.exe"
PACKAGES="$MACOS_TAR $LINUX_DEB"
ASSETS=$(gh release view "$TAG" -R "$REPO" --json assets --jq '.assets[].name')
# The Windows installer, when the workflow built it (repository variable WINDOWS_RELEASE,
# RELEASING.md): signed with the rest, and install.ps1 with it. It is checked like the others.
WINDOWS=0
if echo "$ASSETS" | grep -qxF "$WINDOWS_EXE"; then
  WINDOWS=1
  PACKAGES="$PACKAGES $WINDOWS_EXE"
fi
for f in $PACKAGES; do
  echo "$ASSETS" | grep -qxF "$f" || fail "$f is missing from the draft: wait for the workflow, or re-run its failed jobs."
done

# 3. Download and check where each package comes from (BEFORE any local macOS signing). The
# attestation is the bundle on the draft (<file>.sigstore.json) or, when it is not there any more
# (deleted, or removed by an earlier run), GitHub's copy: `gh attestation verify` without
# --bundle fetches it.
# attested FILE: FILE was built by release.yml from this tag.
attested() {
  set -- "$1" --repo "$REPO" --signer-workflow "$REPO/.github/workflows/release.yml" --source-ref "refs/tags/$TAG"
  if [ -f "$1.sigstore.json" ] && gh attestation verify "$@" --bundle "$1.sigstore.json" >/dev/null 2>"$TMP/attestation.log"; then
    return 0
  fi
  gh attestation verify "$@" >/dev/null 2>"$TMP/attestation.log"
}
# An earlier run (not published, or stopped after its upload) replaced the draft's macOS archive
# with the Developer-ID-signed one, and removed its stale bundle. Sign again from the attested
# original: the copy that run kept in $CACHE, or the Release workflow's artifact (kept 7 days).
original_macos_archive() {
  mkdir -p "$TMP/original"
  if [ -f "$CACHE/$MACOS_TAR" ]; then
    say "The draft's $MACOS_TAR was signed by an earlier run: using the original it kept."
    cp "$CACHE/$MACOS_TAR" "$TMP/original/"
    if [ -f "$CACHE/$MACOS_TAR.sigstore.json" ]; then cp "$CACHE/$MACOS_TAR.sigstore.json" "$TMP/original/"; fi
  else
    RUN=$(gh run list -R "$REPO" --workflow release.yml --branch "$TAG" --event push --status success \
      --limit 1 --json databaseId --jq '.[0].databaseId' 2>/dev/null || true)
    [ -n "$RUN" ] && [ "$RUN" != null ] || return 1
    say "The draft's $MACOS_TAR was signed by an earlier run: downloading the original from workflow run ${RUN}…"
    gh run download "$RUN" -R "$REPO" -n steno-macos -D "$TMP/original" >/dev/null 2>&1 || return 1
  fi
  [ -f "$TMP/original/$MACOS_TAR" ] && attested "$TMP/original/$MACOS_TAR" || return 1
  rm -f "$TMP/$MACOS_TAR" "$TMP/$MACOS_TAR.sigstore.json"
  mv "$TMP/original/"* "$TMP/"
}
say "Downloading the packages…"
for f in $PACKAGES; do
  if echo "$ASSETS" | grep -qxF "$f.sigstore.json"; then
    gh release download "$TAG" -R "$REPO" -D "$TMP" -p "$f" -p "$f.sigstore.json"
  else
    say "$f.sigstore.json is not on the draft: fetching its attestation from GitHub."
    gh release download "$TAG" -R "$REPO" -D "$TMP" -p "$f"
  fi
done
for f in $PACKAGES; do
  if attested "$TMP/$f"; then
    say "Attestation OK: $f"
  elif [ "$f" = "$MACOS_TAR" ] && [ "$DO_APPLE" = 1 ] && original_macos_archive; then
    say "Attestation OK: $f (the original, signed again)"
  else
    sed 's/^/  /' "$TMP/attestation.log" >&2
    [ "$f" != "$MACOS_TAR" ] || [ "$DO_APPLE" = 1 ] \
      || say "If an earlier run signed it with Developer ID, run again without --skip-apple-sign." >&2
    fail "$f was not built by the Release workflow from $TAG: not signing."
  fi
done
if [ "$DO_APPLE" = 1 ]; then
  mkdir -p "$CACHE"
  cp "$TMP/$MACOS_TAR" "$CACHE/"
  if [ -f "$TMP/$MACOS_TAR.sigstore.json" ]; then cp "$TMP/$MACOS_TAR.sigstore.json" "$CACHE/"; fi
fi

# 4. macOS Apple Developer ID signing, notarization, and .dmg packaging (Option A).
if [ "$DO_APPLE" = 1 ]; then
  mkdir -p "$TMP/macos" "$TMP/dmg-window"
  # Of this version, like install.sh below: from the tag verified above.
  for f in background.tiff DS_Store; do
    git show "refs/tags/$TAG:$DMG_WINDOW/$f" > "$TMP/dmg-window/$f" || fail "$TAG has no $DMG_WINDOW/$f."
  done
  tar -xzf "$TMP/$MACOS_TAR" -C "$TMP/macos"
  sign_and_notarize_macos "$TMP/macos"
  # Repackage the .tar.gz with the Developer-ID-signed, notarized and stapled binaries.
  # shellcheck disable=SC2086 # a list of names without spaces
  tar -C "$TMP/macos" -czf "$TMP/$MACOS_TAR" $MACOS_ARCHIVE_FILES
  # Build drag-and-drop .dmg, sign it, notarize it, and staple it.
  build_notarized_dmg "$TMP/macos" "$TMP/$MACOS_DMG" "$TMP/dmg-window"
fi

# 5. Compute SHA256SUMS and sign with the SSH release key.
: > "$TMP/SHA256SUMS"
if [ "$DO_APPLE" = 1 ]; then
  printf '%s  %s\n' "$(sha256 "$TMP/$MACOS_DMG")" "$MACOS_DMG" >> "$TMP/SHA256SUMS"
fi
for f in $PACKAGES; do
  printf '%s  %s\n' "$(sha256 "$TMP/$f")" "$f" >> "$TMP/SHA256SUMS"
done
# The installer of this version, served by the release itself: from the tag verified above.
git show "refs/tags/$TAG:scripts/install.sh" > "$TMP/install.sh" || fail "$TAG has no scripts/install.sh."
printf '%s  %s\n' "$(sha256 "$TMP/install.sh")" install.sh >> "$TMP/SHA256SUMS"
# The quoted value of RELEASE_SIGNERS, on one line or several.
awk '/^RELEASE_SIGNERS=\047/ { on = 1; sub(/^RELEASE_SIGNERS=\047/, "") }
  on { last = sub(/\047$/, ""); print; if (last) exit }' "$TMP/install.sh" > "$TMP/installer-signers"
[ -s "$TMP/installer-signers" ] || fail "no RELEASE_SIGNERS in the install.sh of $TAG."
if [ "$WINDOWS" = 1 ]; then
  # The Windows installer script of this version, from the same tag, and the keys it carries.
  git show "refs/tags/$TAG:scripts/install.ps1" > "$TMP/install.ps1" || fail "$TAG has no scripts/install.ps1."
  printf '%s  %s\n' "$(sha256 "$TMP/install.ps1")" install.ps1 >> "$TMP/SHA256SUMS"
  sed -n "s/^\$ReleaseSigners = '\(.*\)'\$/\1/p" "$TMP/install.ps1" > "$TMP/ps1-signers"
  [ -s "$TMP/ps1-signers" ] || fail "no \$ReleaseSigners in the install.ps1 of $TAG."
fi

# A literal key in git's config (`key::ssh-…` or `ssh-…`) is written to a file:
# ssh-keygen then signs with the agent.
if [ -z "$KEY" ]; then
  KEY=$(git config --get user.signingkey || true)
  [ -n "$KEY" ] || fail "no key: pass --key, set KHAIRAN_RELEASE_KEY, or git config user.signingkey."
fi
case "$KEY" in
  key::*) printf '%s\n' "${KEY#key::}" > "$TMP/key.pub"; KEY="$TMP/key.pub" ;;
  ssh-*|sk-ssh-*|ecdsa-*|sk-ecdsa-*) printf '%s\n' "$KEY" > "$TMP/key.pub"; KEY="$TMP/key.pub" ;;
  # A literal "~/": git config and --key values are not expanded by a shell.
  \~/*) KEY="$HOME/${KEY#\~/}" ;;
esac
[ -f "$KEY" ] || fail "key not found: $KEY"

say ""
say "SHA256SUMS for Khairan $VERSION:"
sed 's/^/  /' "$TMP/SHA256SUMS"
say "Signing with $KEY (namespace $NAMESPACE)…"
ssh-keygen -Y sign -q -f "$KEY" -n "$NAMESPACE" "$TMP/SHA256SUMS" \
  || fail "signing failed (key unlocked, or in the SSH agent?)."

# Same check as the installers. signed_by FILE: the signature matches a key of that signers file.
signed_by() {
  for p in $(grep -v '^#' "$1" | awk 'NF {print $1}' | sort -u); do
    if ssh-keygen -Y verify -f "$1" -I "$p" -n "$NAMESPACE" \
        -s "$TMP/SHA256SUMS.sig" < "$TMP/SHA256SUMS" >/dev/null 2>&1; then
      return 0
    fi
  done
  return 1
}
# Against the keys on main: a wrong key is caught here.
signed_by "$TMP/release-signers" || fail "the signature does not match any key in release-signers: wrong key? Nothing was uploaded."
# Against the keys this release's installer carries: otherwise it could not install it.
signed_by "$TMP/installer-signers" || fail "the install.sh of $TAG does not trust this key: nothing was uploaded."
if [ "$WINDOWS" = 1 ]; then
  signed_by "$TMP/ps1-signers" || fail "the install.ps1 of $TAG does not trust this key: nothing was uploaded."
  say "Signature OK. The install.ps1 of this release trusts:"
  grep -v '^#' "$TMP/ps1-signers" | awk 'NF' | sed 's/^/  /'
fi
say "Signature OK. The install.sh of this release trusts:"
grep -v '^#' "$TMP/installer-signers" | awk 'NF' | sed 's/^/  /'

# 6. Upload, then publish.
set -- "$TMP/install.sh"
[ "$WINDOWS" = 1 ] && set -- "$@" "$TMP/install.ps1"
if [ "$DO_APPLE" = 1 ]; then
  set -- "$TMP/$MACOS_DMG" "$TMP/$MACOS_TAR" "$@"
fi
gh release upload --clobber "$TAG" -R "$REPO" "$@" "$TMP/SHA256SUMS" "$TMP/SHA256SUMS.sig"
if [ "$DO_APPLE" = 1 ]; then
  # The macOS .tar.gz was re-signed and notarized locally, so the pre-signing CI attestation no
  # longer matches its hash; delete the stale bundle from the draft if gh supports it.
  gh release delete-asset "$TAG" "$MACOS_TAR.sigstore.json" -R "$REPO" --yes >/dev/null 2>&1 || true
fi
if [ "$WINDOWS" = 1 ]; then
  say "install.sh, install.ps1, SHA256SUMS and SHA256SUMS.sig are on the draft."
else
  say "install.sh, SHA256SUMS and SHA256SUMS.sig are on the draft, without a Windows installer (RELEASING.md, \"Windows package\")."
fi
if [ "$YES" != 1 ]; then
  printf 'Publish Khairan %s now? The release becomes immutable. [y/N] ' "$VERSION"
  read -r answer < /dev/tty || answer=""
  case "$answer" in
    y|Y|yes|o|O|oui) ;;
    *) say "Not published. Run again with --yes, or publish the draft on GitHub."; exit 0 ;;
  esac
fi
gh release edit "$TAG" -R "$REPO" --draft=false >/dev/null
rm -rf "$CACHE"
say "✅ Khairan $VERSION is published: https://github.com/$REPO/releases/tag/$TAG"
