# Releasing a version

A version is a **signed tag** `vX.Y.Z` on `main`, from 2.0.0 (the 1.2.x bridge comes from
`release/1.2`: "Bridge releases (1.2.x)" below). Pushing it runs the **Release** workflow
(`.github/workflows/release.yml`), which builds the prebuilt packages, attests them and
attaches them to a draft release. The maintainer then signs and publishes it from their own
computer (`scripts/sign-release.sh`): **the release key never goes to GitHub**, and the
workflow cannot publish anything by itself. Installed apps detect the new release (GitHub
public API, every 6 hours) and offer to install it:

- **prebuilt install** (`scripts/install.sh` or the `.deb`): the app downloads the new
  package, checks it against the signed `SHA256SUMS`, then installs it (on the Mac, a release
  signed with Apple Developer ID, from 2.0.0, keeps its signature and an older one is signed with
  the local identity, except when Sténo 1.2.1 installs it: "Bridge releases (1.2.x)" below;
  `apt` on Linux);
- **build from source** (`make install`): the app moves the clone to the tag, checks its
  signature, then runs `make install`. If the build is blocked (missing tools), it offers the
  prebuilt package instead, after the user confirms (`khairan update --install --prebuilt`).

## Steps

1. **Version pull request.** On a branch, change the version number everywhere (app, CLI,
   core, UI, sidecar, phone and watch apps; the script works on macOS and Linux):
   ```sh
   scripts/bump-version.sh 2.0.0
   git commit -am "Version 2.0.0"
   ```
   The script stops, naming the file, if one of them did not take the new number (edited by
   hand, reformatted), and a core test (`every_copy_of_the_version_agrees`) fails in CI when
   the copies disagree. The Android and Wear OS apps have no copy: they read `Cargo.toml` and
   compute Android's version code from it (2.1.3 gives 20100399, the watch adds 1000000000;
   `app/mobile/gen/android/buildSrc`, `AppVersion.kt`), so a later version always installs over
   an earlier one. A test build of a version takes `KHAIRAN_TEST_BUILD=0` to `98`: it installs
   over the release before, and the release over it. This workflow releases none of the phone
   and watch apps. Open a pull request; once CI is green, merge it into `main`. Before
   tagging, build and try the signed `.dmg` on your Mac ("Testing the .dmg before a release"
   below): a tag cannot be taken back. The 2.0.0 pull request also removes the blocks between
   `<!-- until-2.0.0 … -->` and `<!-- /until-2.0.0 -->` in `README.md`, `README.fr.md`,
   `docs/guide/installation.md` and `docs/guide/installation.fr.md`.
2. **Tag** (signed with the SSH release key; administrators only):
   ```sh
   git checkout main && git pull
   git tag -s v2.0.0 -m "Khairan 2.0.0"
   git push origin v2.0.0
   ```
3. **The workflow** then, without anything else to do:
   - checks that the tag is annotated, carries its own name, points to a commit on `main`, is
     signed by a key from `crates/khairan-core/release-signers` (read from `main`), is 2.0.0 or
     later (`main` publishes no 1.x release, `docs/decisions.md`, D-019), and matches the
     version in `Cargo.toml`;
   - creates a **draft** release titled `Khairan X.Y.Z` with notes generated from the pull requests;
   - builds the packages, in jobs that can only read the repository;
   - once they are built, a separate job (no checkout, no build) checks that each package is the
     one its build job produced, attests it (GitHub artifact attestation,
     `<file>.sigstore.json`) and attaches them to the draft:
     - `Khairan-X.Y.Z-macos-arm64.tar.gz`: `Khairan.app` (with the Swift sidecar, the local AI
       helper and the licenses of the libraries), the `khairan` CLI, `Khairan.entitlements`,
       `LICENSE` and `NOTICE.md`, initially ad hoc signed by the runner;
     - `khairan_X.Y.Z_amd64.deb`: the Debian / Ubuntu package, built on Ubuntu 22.04 (the
       oldest supported system: binaries run on their build system's glibc or a newer one).
       The job fails if a binary needs a newer glibc than the package's `libc6` dependency
       (`tauri.conf.json`, kept equal to `MIN_GLIBC` in `scripts/install.sh` by a test), then
       installs and smoke-tests the package on the runner and in bare Ubuntu 22.04 / 24.04
       and Debian 12 / 13 containers;
     - `Khairan-X.Y.Z-windows-x64-setup.exe`: the Windows installer ("Windows package" below);
   - checks that each package and its attestation are on the draft. It never publishes.

   When the version has notes of its own (`docs/release-notes-X.Y.Z.md`, merged with its pull request),
   put them in place of the generated ones as soon as the draft is ready:
   ```sh
   gh release edit vX.Y.Z -R khairan-app/khairan --notes-file docs/release-notes-X.Y.Z.md
   ```
4. **Sign, notarize, build the `.dmg`, and publish**, on your Mac, from an up-to-date clone
   (needs `gh` signed in, `git`, `ssh-keygen`, your **Developer ID Application** certificate in
   the login keychain, and a `notarytool` keychain profile — default `khairan-notary`):
   ```sh
   # One-time setup on the maintainer's Mac:
   # 1. Create a "Developer ID Application" certificate in Apple Developer → Certificates and
   #    import it into Keychain Access (login keychain).
   # 2. Store App Store Connect API credentials for notarization:
   #    xcrun notarytool store-credentials khairan-notary \
   #      --apple-id "<you@example.com>" --team-id "<TEAM_ID>" --password "<app-specific-password>"
   #
   # For every release:
   scripts/sign-release.sh 2.0.0
   ```
   Neither the SSH release key nor the Apple Developer ID certificate ever goes to GitHub.
   The SSH key is git's `user.signingkey` (the one that signed the tag), or `--key <file>`: a
   private key, or a public key whose private half is in the SSH agent (hardware key,
   Secretive, 1Password…). The script finds your Developer ID Application certificate with
   `security find-identity` and signs with its SHA-1 hash (the same certificate in the login and
   System keychains counts once). Pass `--apple-identity <SHA-1 or name>` if you hold several
   different ones, `--notary-profile <name>` to use another keychain profile, or
   `--skip-apple-sign` for non-macOS/test runs. The script checks, before uploading anything:
   - the version is 2.0.0 or later (D-019), and the tag is signed by a key from
     `crates/khairan-core/release-signers` (read from `main`) and is on `main`;
   - the release is still a draft and holds the packages;
   - each package was built by `release.yml` from this tag (`gh attestation verify`, with the
     `.sigstore.json` bundle on the draft, or the attestation fetched from GitHub when the bundle
     is gone);
   - on macOS: extracts `Khairan.app` and the `khairan` CLI, signs every binary inside-out with
     `Developer ID Application` (`--timestamp --options runtime`, never `--deep`), including the
     copy of the CLI inside the app (`Khairan.app/Contents/MacOS/khairan`, put there by
     `release.yml`; added from the standalone CLI when an older archive lacks it), notarizes and
     staples `Khairan.app`, verifies Gatekeeper (`spctl --assess`), repackages
     `Khairan-X.Y.Z-macos-arm64.tar.gz`, and builds, signs, notarizes and staples
     `Khairan-X.Y.Z-macos-arm64.dmg` (`Khairan.app` only: its CLI is the one inside the app), with
     the window of `packaging/macos/dmg` taken from the tag ("The window of the .dmg" below);
   - the signature of `SHA256SUMS` (namespace `steno-release`) verifies against
     `release-signers`.

   `SHA256SUMS` lists `Khairan-X.Y.Z-macos-arm64.dmg`, `Khairan-X.Y.Z-macos-arm64.tar.gz`,
   `khairan_X.Y.Z_amd64.deb` and `install.sh`, the installer as it is in the signed tag; with the
   Windows package, also `Khairan-X.Y.Z-windows-x64-setup.exe` and `install.ps1`.
   Before asking, the script shows the keys that installer trusts: only yours should be there.
   It then uploads the signed `.dmg` and `.tar.gz`, `install.sh` (and `install.ps1`), `SHA256SUMS` and
   `SHA256SUMS.sig`, asks for confirmation (`--yes` to skip) and publishes. Installers refuse a
   release without a valid `SHA256SUMS.sig`.
5. **Check** the published release: `Khairan-X.Y.Z-macos-arm64.dmg`,
   `Khairan-X.Y.Z-macos-arm64.tar.gz`, `khairan_X.Y.Z_amd64.deb`, `install.sh` and
   `SHA256SUMS` / `SHA256SUMS.sig` are there, as well as
   `Khairan-X.Y.Z-windows-x64-setup.exe` and `install.ps1` when the release has it, and the notes
   read well. The notes are shown in Settings → Updates; edit them on GitHub if needed (the text can
   change, the files and the tag cannot).
   Then have the [Homebrew tap](https://github.com/khairan-app/homebrew-tap) take it, rather than wait
   for its daily run: `gh workflow run update.yml --repo khairan-app/homebrew-tap`. It accepts only a
   `SHA256SUMS` signed by the key in its own `release-signers`: when the release key changes, change it
   there too.
   The demo on khairan.app is the interface of the last release: build it from the tag
   (`cd app/ui && npm ci && npm run build:demo`) and give the content of `app/ui/dist-demo` to the website, as it is.
6. **Keep this version's data folder**, in a small pull request once the release is published:
   ```sh
   fixtures/data-folders/generate.sh v2.0.0
   ```
   The script builds the tagged `khairan` CLI and plays a made-up scenario with it (sample
   meeting, confidential meeting, project, settings, `.khairan` export); the result goes to
   `fixtures/data-folders/v2.0.0/`. `crates/khairan-cli/tests/data_folders.rs` opens every such
   folder with the current core, so a later change that loses data written by this version
   fails CI. The folder also gets `device-sync.json`, what this version's devices say to the
   user's other ones: `cargo test -p khairan-core --lib versions_tests` has the current core read it,
   so a change that a phone or a computer left at this version would not understand fails CI too.
   Same for `wrist.json`, what this version's phone app and watch apps say to each other, once it has them: the
   tests of the three apps read it.
   A folder is never regenerated: it stands for what that version's users have on disk. So when a
   version is the first to keep something for the user (notes in 1.2.0, their folders and the trash
   in 2.0.0), add it to the scenario of `generate.sh` before writing its folder, and to `data_folders.rs`.

## Testing the .dmg before a release

The Apple steps (Developer ID signature, notarization, stapling, Gatekeeper) only run on the
maintainer's Mac, after the tag: a problem found there (notarization rejecting a binary, a missing
entitlement, a helper the hardened runtime stops) costs a version. Try them first, on the commit
you are about to tag, from your clone on your Mac (same prerequisites as step 4: the
Developer ID Application certificate and the `khairan-notary` profile; plus what `make install`
needs to build):

```sh
git checkout main && git pull
scripts/sign-release.sh --local
```

`--local` builds the app and the CLI from the working tree as `release.yml` does (`make app cli`,
then the same layout: `Khairan.app` with the audio sidecar, `khairan-llm` and the CLI copied to
`Contents/MacOS/khairan`, `Khairan.entitlements`, the notices), signs it ad hoc as the workflow
does, then runs **the same functions as step 4**: inside-out Developer ID signing, notarization of
the app and the CLI, stapling, `spctl --assess`, and the signed, notarized and stapled `.dmg`. It
also starts each program of the signed app (`--version`), which the hardened runtime would stop if
a library it loads is not allowed. The result is `dist/Khairan-X.Y.Z-local-<commit>-macos-arm64.dmg`
(`dist/` is ignored by git): a name no release asset has. Nothing goes to GitHub: no draft, no tag,
no SSH signature, no `SHA256SUMS`.

- It refuses a working tree with uncommitted changes, so that the `.dmg` is exactly that commit;
  `--allow-dirty` builds it anyway and adds `-dirty` to the name.
- `--app path/to/Khairan.app` signs an app already built instead of building again (its
  `Contents/MacOS/khairan`, else `target/release/khairan`, is the CLI); `--out <folder>` writes the
  `.dmg` elsewhere. `--apple-identity` and `--notary-profile` work as for a release.
- Notarization sends the app to Apple, as a release does, and takes a few minutes.

To try it as a user would after a download, mark it as downloaded, check it and open it (the
script prints these lines with the path):

```sh
xattr -w com.apple.quarantine "0081;$(printf %x $(date +%s));Safari;" dist/Khairan-*-local-*.dmg
spctl --assess --type open --context context:primary-signature --verbose=2 dist/Khairan-*-local-*.dmg
open dist/Khairan-*-local-*.dmg
```

The window shows Khairan, an arrow and the Applications folder over a green picture ("The window of
the .dmg" below). Drag `Khairan.app` to Applications and open it: macOS should only ask whether to
open an app downloaded from the Internet, nothing about an unidentified developer. Installing it **replaces
`/Applications/Khairan.app`** (quit Khairan first; your data stays). The next update, or `make
install`, replaces it again.

### The window of the .dmg

What the Finder shows when the image is opened is in `packaging/macos/dmg/`:

- `background.svg`, the drawing, to edit with any tool. It says where to drag the app in French and
  in English: the Finder shows the same picture whatever the language of the Mac;
- `background.tiff`, that drawing at both screen densities, and `DS_Store`, the size of the window
  and the places of the two icons. `python3 scripts/dmg-window.py` makes both (it draws with the
  Chromium of `app/ui`'s tests, or Google Chrome).

After a change, open an image in the Finder and look at it, in light and in dark mode:
`scripts/sign-release.sh --local --allow-dirty --app /Applications/Khairan.app` makes one without
building the app again. Three things break it without a word:

- the volume is named `Khairan`, whatever the version: the Finder finds the picture by that name;
- `DS_Store` has no `pBBk` record, which the Finder and older tools write: with it, macOS 26.2 and
  later show no picture;
- the Finder writes the names under the icons in black over a picture, in dark mode too: the drawing
  keeps a light ground there.

### The path from 1.2.1 (2.0.0 only)

Before tagging 2.0.0, check what an update does to the signature and the permissions on the path
1.2.1 → 2.0.0 → the next version (#1341). After each step, run
`codesign -dvv /Applications/Khairan.app 2>&1 | grep -E '^(Identifier|Authority|Signature)'`,
open Khairan, start listening, and note which permissions macOS asks for and whether the meeting
gets both the microphone and the system audio.

**Before 2.0.0 is public**, the apps do not see a draft release (they read the latest published
one), so no update can be run. The signatures each step leaves can be reproduced by hand, with
the `.dmg` of `scripts/sign-release.sh --local`. This replaces `/Applications/Khairan.app`; use a
spare Mac or user account, or run `tccutil reset All app.khairan.app` first (you grant the
permissions again).

1. What 1.2.1's installer does to 2.0.0: drag `Khairan.app` from the `.dmg` to Applications, then
   sign it again as that installer does (choose "Allow" if macOS asks about the key):
   ```sh
   xattr -dr com.apple.quarantine /Applications/Khairan.app
   ID=$(sh scripts/local-signing.sh)
   codesign --force --deep --options runtime \
     --entitlements app/src-tauri/macos/Khairan.entitlements --sign "$ID" /Applications/Khairan.app
   ```
   Expected: `Authority=Khairan Local Signing`.
2. The next version, installed by 2.0.0's updater, which keeps the Developer ID signature: quit
   Khairan and drag `Khairan.app` from the same `.dmg` over it. Expected:
   `Authority=Developer ID Application: …`. Whether macOS asks again here is what the notes
   announce with "may": if it does not, or if it keeps the permissions shown as granted but the
   meeting has no sound, correct the notes' text before publishing.
3. The `.dmg` or the README's command: after `tccutil reset All app.khairan.app`, install from the
   `.dmg` without signing again, grant the permissions, then drag it over once more. Expected: a
   Developer ID signature both times, and no second prompt.

`make install` puts your own build back afterwards.

**Only once releases are published** can the updaters themselves be tried: Sténo 1.2.1 →
2.0.0 from Settings → Updates (download, key prompt, removal of `Steno.app`, restart) after
2.0.0 is out, on a spare Mac or user account with 1.2.1; then 2.0.0 → the next version, once that
one is published.

## Bridge releases (1.2.x)

Sténo 1.x installs reach Khairan 2.0 through **1.2.1**, a bridge release (`docs/decisions.md`,
D-019): Sténo 1.2.0 plus an updater that knows the Khairan asset names, archive layout and
binaries of 2.0.0 and later. `main` already carries the rename, so the bridge has its own branch:

- **`release/1.2`**, created from the `v1.2.0` tag, is protected like `main` by the ruleset
  "Protection de release/1.2" (`.github/rulesets/release-1.2.json`, checked by
  `scripts/check-rulesets.sh`): pull requests only, the green `CI` check, signed commits, linear
  history, no force-push or deletion. Changes reach it by pull request into `release/1.2`; they
  do not go to `main`, and `main`'s changes do not go to it.
- Its tags (`v1.2.1`, the last 1.x release: `docs/decisions.md`, D-021) are signed by an
  administrator like any other, on a commit of `release/1.2`. A tag runs the workflow file of the
  commit it points to: **that branch's own** `.github/workflows/release.yml` builds the draft (Sténo names:
  `Steno-1.2.1-macos-arm64.tar.gz`, `steno_1.2.1_amd64.deb`), and that branch's own
  `scripts/sign-release.sh` signs and publishes it: run it from a checkout of `release/1.2`.
  `main`'s copies refuse any version below 2.0.0. The copies at `v1.2.0` still require the
  tagged commit to be on `main` (and `sign-release.sh` still names `GetSteno/Steno`): the
  bridge's pull request into `release/1.2` makes both accept a commit of `release/1.2` instead,
  before `v1.2.1` is tagged.
- **Order** (D-019):
  1. publish 1.2.1 (its notes say that 1.x users update to 1.2.1 first, then to 2.0.0);
  2. keep it the latest release long enough for 1.x installs to pick it up (they check every 6
     hours while running);
  3. then release 2.0.0 from `main`. Its notes say what to do from each 1.x version, and that
     macOS asks for its permissions again (new bundle identifier, D-015). A 1.x install that
     skipped 1.2.1 is reinstalled with the `.dmg` or the README's install command. They also say
     that macOS may ask once more at the next update: 2.0.0 installed by Sténo 1.2.1 loses its
     Developer ID signature, because 1.2.1 runs its own copy of `scripts/install.sh`, which signs
     the app again with the Mac's local identity; the next update, run by 2.0.0's copy, puts the
     Developer ID one back (#1341, D-021). "Update to 1.2.1 first" (D-019) holds until 2.0.0 is
     published: these notes are read afterwards, when an older Sténo is no longer offered 1.2.1,
     so they go by the version the reader has. They are in
     [`docs/release-notes-2.0.0.md`](docs/release-notes-2.0.0.md), in French and in English, with a
     summary of what is new. Before signing the draft, put them in place of its generated notes (a
     list of more than 300 pull requests, of which the app shows the first 20,000 characters):

     ```sh
     gh release edit v2.0.0 -R khairan-app/khairan --notes-file docs/release-notes-2.0.0.md
     ```

     Then check the signature path ("The path from 1.2.1", above).

  A 1.x fix published after 2.0.0 (it would take a new decision, D-021) must not become the
  repository's "Latest" release (what the apps' update check reads): publish it with `gh release edit v1.2.Y --draft=false --latest=false`.

## Windows package

From 2.1.0, the workflow also builds `Khairan-X.Y.Z-windows-x64-setup.exe`, published as a **beta**
(`docs/decisions.md`, D-036): a per-user NSIS installer (`app/src-tauri/tauri.windows.conf.json`; issue #971)
that installs into `%LOCALAPPDATA%\Programs\Khairan`, outside Sténo's data folder
(`app/src-tauri/windows/installer-hooks.nsh`). It carries **no Authenticode signature** (D-005): like the other
packages, it is attested and listed in the signed `SHA256SUMS`, and `scripts/install.ps1` and the in-app update
refuse it unless the signature and the hash check out.

Its `windows` job runs only when the repository variable `WINDOWS_RELEASE` is `true` (repository
administrators: Settings → Secrets and variables → Actions → Variables, or
`gh variable set WINDOWS_RELEASE --body true -R khairan-app/khairan`). `attach` and `draft-complete` then
require the Windows installer and its attestation like the other two packages, and `scripts/sign-release.sh`
signs it with the rest: when the draft holds it, `SHA256SUMS` also lists it and the tag's `install.ps1`
(attached to the release), and the script checks that `install.ps1` trusts the signing key. To stop
publishing it, set the variable to anything else: releases go on without it, and installed Windows apps then
see no update for that version (no installer to download).

For a release that holds it:

- **Before the tag**, `gh variable get WINDOWS_RELEASE -R khairan-app/khairan` answers `true`. Otherwise no job
  fails: the release goes on without the installer, and `sign-release.sh` says so before it asks whether to publish.
- **Before the tag** too, try the package on a real Windows 11 computer, with a real call: those tried on GitHub's
  machines are stand-ins (#958). A pull request that touches `release.yml` builds it (dry run: installed
  silently, started, installed again and removed on a Windows runner) and keeps it for a week (artifact
  `steno-windows`).
- **The notes** of the first one say what D-005 asks: that the installer is not signed, what SmartScreen
  shows and how to go on, and that Smart App Control may refuse it. The word is **beta**, as in
  `docs/guide/installation.md` and `SECURITY.md` → *Signing*.
- **khairan.app** offers the installer once the release is published, not before.

Once Windows is out of beta, make the installer mandatory in `sign-release.sh` (move it into `PACKAGES`).

## Phone app on Google Play

Nothing of this is in CI: the store's upload key stays with whoever publishes. A release build of the phone or Wear OS app is
signed when `app/mobile/gen/android/keystore.properties` exists (ignored by git), and unsigned otherwise:

```
storeFile=/absolute/path/to/upload-key.jks
keyAlias=upload
password=…
```

Keep the key and its password outside the repository, with a copy elsewhere (Google can reset a lost upload key, which takes
days). Then, from `app/mobile`, with the SDK, NDK and JDK set as for any Android build:

```bash
KHAIRAN_TEST_BUILD=1 ../ui/node_modules/.bin/tauri android build --aab --target aarch64 --ci   # a test build
../ui/node_modules/.bin/tauri android build --aab --target aarch64 --ci                        # a release
```

Google Play never takes a version code twice: number each test build of a version higher than the one before (1 to 98); the
release of that version ends in 99. The bundle is in `gen/android/app/build/outputs/bundle/universalRelease/`.

## Speech models

The speech models of the Linux and Windows sidecars are the files of a release of their own,
`models-1`: exact copies of files of the sherpa-onnx project, which replaces its own under the same
name. It is a prerelease, so it never becomes the "Latest" release (what the apps' update check
and `install.sh` read), and its tag starts no workflow. **Never delete it, nor its tag**: every
version that names it downloads from it. Its files cannot change: another model, or another build
of one, takes a new release.

1. Download the new file into an empty folder. Compare it with the current one (accuracy,
   memory and time: `docs/spikes.md`, S6, and `crates/khairan-audio-linux/README.md`, "Memory"),
   and read its license: only one that lets anyone copy the file, for any use.
2. Create the release as a draft with **all** the files, since a version downloads them from one
   release, and `speech-models-licenses.txt` (author, license, what was changed, where and when it was
   copied):

   ```sh
   gh release create models-2 -R khairan-app/khairan --draft --prerelease --latest=false \
     --target main --title "Speech models 2" --notes-file notes.md <files> speech-models-licenses.txt
   ```
3. Compare the SHA-256 GitHub computed with yours, then publish, and check that the latest version
   is still the app's:

   ```sh
   gh release view models-2 -R khairan-app/khairan --json assets --jq '.assets[] | .digest + "  " + .name'
   gh release edit models-2 -R khairan-app/khairan --draft=false --prerelease --latest=false
   gh api repos/khairan-app/khairan/releases/latest --jq .tag_name
   ```
4. In a pull request, change `RELEASE` and `Asset::sha256`
   (`crates/khairan-audio-common/src/models.rs`), the table of
   `crates/khairan-audio-linux/README.md`, `SECURITY.md` and `NOTICE.md`.

## If something fails

- **A package job fails**: the release stays an unpublished draft that users never see, with no
  package on it (both are attached together). Fix the cause if it is in the workflow environment
  and re-run the failed jobs; the draft is reused. The packages already built are kept 7 days:
  after that, re-run all jobs. Both jobs build with the exact Rust version pinned in `release.yml`, so a re-run
  uses the same compiler as the first attempt (CONTRIBUTING.md, "Rust version").
- **The code itself is wrong**: never move or delete the tag. Delete the draft, fix it on
  `main`, and release the next patch version.
- **Signed, not published** (answered no, or `gh` failed): run the script again, or publish
  the draft on GitHub; it already carries the signature. A run that stopped half way can be run
  again too. The first run replaced the draft's macOS archive with the Developer-ID-signed one
  and removed its attestation bundle, which no longer matched. The next run signs and notarizes
  again from the attested original: the copy kept in `.git/khairan-release/vX.Y.Z/` (removed
  once published), or the Release workflow's artifact (kept 7 days) from another clone. A
  missing `.sigstore.json` is fetched from GitHub.
- **Already published**: releases are immutable (repository setting): files can no longer
  be added or replaced and the tag cannot move. Release the next version.

## Verifying a package

Anyone can check a package, or the release's `install.sh`, against the signed checksums (the installers run the same check
before installing anything; `release-signers` comes from `main`):

```sh
ssh-keygen -Y verify -f crates/khairan-core/release-signers -I contact@khairan.app \
  -n steno-release -s SHA256SUMS.sig < SHA256SUMS
shasum -a 256 -c --ignore-missing SHA256SUMS
```

and that it was built by this workflow from this tag (the signing script runs this check):

```sh
gh attestation verify khairan_2.0.0_amd64.deb \
  --bundle khairan_2.0.0_amd64.deb.sigstore.json \
  --repo khairan-app/khairan \
  --signer-workflow khairan-app/khairan/.github/workflows/release.yml \
  --source-ref refs/tags/v2.0.0
```

Without `--bundle`, `gh` fetches the attestation from GitHub instead. The macOS
`.tar.gz` and `.dmg` of a published release are the Developer-ID-signed ones (step 4), which no
attestation covers: check them with `SHA256SUMS`. An attestation names the repository as it was
called when the package was built, and keeps that name:

- **2.0.0 and later**: `khairan-app/khairan`, as above.
- **1.0.2 to 1.2.0** (`Steno-…` / `steno_…` files): built in `GetSteno/Steno`, since renamed
  `khairan-app/khairan`. Give `GetSteno/Steno` to `--repo` and `--signer-workflow`; with
  `khairan-app/khairan`, `gh` finds the attestation but refuses it (`expected
  SourceRepositoryOwnerURI to be https://github.com/khairan-app, got https://github.com/GetSteno`).
  GitHub redirects the old name, so this works with or without `--bundle`.
- **Up to 1.0.1**: built in `NakileSolutions/Steno` (D-010): give that repository to `--repo` and
  `--signer-workflow`, **with `--bundle`** (the release's `.sigstore.json`). GitHub no longer
  serves those attestations: the recreated `NakileSolutions/Steno` (D-011) has none, and neither
  `khairan-app/khairan` nor `GetSteno/Steno` returns them.

## Rules

- Versions are published on `khairan-app/khairan` only (formerly `GetSteno/Steno`, renamed
  with the product: D-015; GitHub redirects the old name). `NakileSolutions/Steno`, where Sténo
  lived up to 1.0.1, stays archived with a copy of the 1.0.2 release, which moves the installs
  still following it to `GetSteno/Steno` (`docs/decisions.md`, D-010 and D-011): never push a tag
  or publish a release there again, and never delete that repository or its 1.0.2 release.
- `main` publishes 2.0.0 and later only (D-019): its `release.yml` and `sign-release.sh`
  refuse a lower version. 1.x versions come from `release/1.2` only (next section).

- `main` only accepts pull requests, with green CI and signed commits. The ruleset requires the
  `CI` check (`.github/rulesets/main.json`), which passes only when every CI job passed or was
  skipped by its path filter. The files in `.github/rulesets/` are the source of truth for the
  branch and tag rulesets: `scripts/check-rulesets.sh` (read-only) shows how the rulesets
  GitHub enforces differ from them; apply a file with
  `gh api -X PUT repos/khairan-app/khairan/rulesets/<id> --input .github/rulesets/<file>.json`.
- Only the version pull request changes the version number.
- The version number follows the stable interfaces listed in `docs/contracts.md`
  (Compatibility): a 2.x version only adds to them; a change that breaks one waits for 3.0.
  The release notes name what a version deprecates.
- Tags are signed with the SSH release key. The real checks are the **Release** workflow
  (keys read from `main`, tagged commit on `main`) and the app (keys compiled in, tag on
  `main`): `git verify-tag` against `crates/khairan-core/release-signers` in the workflow, and
  the app's own SSH signature verifier (Rust, `crates/khairan-core/src/updates/sshsig.rs`, no
  `ssh-keygen`). The tag ruleset
  (`.github/rulesets/tags.json`) only stops tags from being created, moved or deleted by
  anyone but administrators; it does not require signatures, which those checks verify. To change keys: first release, signed with the old
  key, a version that adds the new key to that file on `main` (and to `RELEASE_SIGNERS` in
  `scripts/install.sh`: a test keeps them identical), then sign the following versions with
  the new one. Each key line allows the `git` (tags) and `steno-release` (checksums)
  namespaces. The app's verifier is stricter than `ssh-keygen`: **Ed25519 keys only**
  (`ssh-ed25519`, not ECDSA, RSA or hardware `sk-` keys), and a line counts only with an
  explicit `namespaces="…"` option and no other option. A key of another type needs a release
  that teaches the verifier that algorithm before any version is signed with it.
- Release `X.Y.Z` before this was signed: `FIRST_SIGNED` in `scripts/install.sh` is the first
  version that carries `SHA256SUMS.sig`; older versions are still checked with their
  attestation (GitHub CLI needed). A test checks it is not after the next release.
- A published tag is never moved or deleted: if something is wrong, release the next version.
- `X.Y.Z` versions only, and no pre-release channel: a tag with a suffix (`v0.5.0-rc1`) starts
  no release workflow, and `scripts/bump-version.sh`, `scripts/sign-release.sh` and
  `scripts/install.sh` refuse such a version (a core test keeps them in step). To let testers
  try a risky change first, point them to the packages its pull request's CI builds (the
  unsigned `.deb` artifact, kept a week; `scripts/install.sh` does not install it), then
  release `X.Y.Z` once they are happy.
- Prebuilt packages exist for Apple Silicon Macs, Debian / Ubuntu amd64 and Windows x64 (in beta,
  "Windows package" above) only. Windows 11 on ARM runs the x64 one, more slowly. Other machines (Intel
  Macs, arm64 Linux, other distributions) build from source.
