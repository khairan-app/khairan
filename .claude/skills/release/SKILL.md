---
name: release
description: Prepare a new Sténo version (X.Y.Z everywhere, release PR, signed tag). Use for "ship 0.3.0", "prepare a release", "bump the version".
---

# Release a version

Reference procedure: `RELEASING.md`. Tagging is restricted to administrators: an agent
prepares the PR and stops there, unless the maintainer explicitly asks for more.

1. Start from an up-to-date `main`, on a `version-X.Y.Z` branch.
2. `scripts/bump-version.sh X.Y.Z` (Cargo workspace including the Linux sidecar, Tauri, UI, Swift
   sidecar, lockfiles; the script works on macOS and Linux). It stops, naming the file, if one copy
   did not take the new number. Check the diff: only version numbers and lockfiles.
   For 2.0.0, also remove the `until-2.0.0` blocks (`RELEASING.md`, step 1, lists the files).
   Notes written for the version (`docs/release-notes-X.Y.Z.md`, in French and in English, as those of
   2.0.0 and 2.1.0) replace the draft's generated ones (`RELEASING.md`, step 3): correct them if what they
   say changes before the tag.
3. Signed commit "Version X.Y.Z", then a PR listing the user-visible changes since the
   previous version (`git log --oneline vPREVIOUS..`). The maintainer merges, then tries the
   signed `.dmg` on their Mac before tagging: `scripts/sign-release.sh --local` (`RELEASING.md`,
   "Testing the .dmg before a release"; it uses their Developer ID: never run it for them).
4. After the merge, by an administrator:
   `git checkout main && git pull && git tag -s vX.Y.Z -m "Khairan X.Y.Z" && git push origin vX.Y.Z`.
   The release workflow (`.github/workflows/release.yml`) checks the tag and drafts the GitHub
   release with both packages and their attestations. It holds no key and never publishes.
5. Then, on the maintainer's computer only (the release key never goes to GitHub or to an
   agent): `scripts/sign-release.sh X.Y.Z` checks the tag and attestations, signs
   `SHA256SUMS`, attaches it with `SHA256SUMS.sig` and publishes. Never run it for them.
   From 2.0.0 only: `main`'s workflow and script refuse a lower version (D-019); a 1.2.x bridge
   release comes from the `release/1.2` branch (`RELEASING.md`, "Bridge releases (1.2.x)").
6. A published tag is never moved or deleted: if something is wrong, release the next version.
7. Once the release is published, a small PR with its data folder:
   `fixtures/data-folders/generate.sh vX.Y.Z` (builds the tagged CLI, plays the made-up scenario,
   writes `fixtures/data-folders/vX.Y.Z/`). `cargo test -p khairan-cli --test data_folders` and
   `cargo test -p khairan-core --lib versions_tests` must pass.

Reminder: installed apps update themselves, whether they came from the prebuilt package
(`scripts/install.sh`, the `.deb`) or from source (`make install`): a broken release reaches
both, and blocks their next automatic update (`RELEASING.md`).
Run `make test` (and `make install` on macOS, `make deb` on Linux) before opening the PR.
