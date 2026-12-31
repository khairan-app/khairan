use super::explain::{FAILURE_CAUSES, INSTALL_SCRIPT, explain_failure, sources_blocker};
use super::install::{app_dir_of, build_release, fetch_origin, why_it_failed};
use super::sshsig::testing::TestKey;
use super::verify::{check_release_commit, git};
use super::*;
use std::process::Command;

/// `git -C <dir>` for the repositories the tests create, without the user's global or system
/// configuration (signing program, hooks through `core.hooksPath`…): the tests get the same
/// result on every machine, and nothing of the user's runs on their commits.
fn test_git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").args(["-c", "core.hooksPath=/dev/null", "-C"]).arg(dir);
    c
}

/// Folder of empty executables named `names`, to stand for installed tools in a `PATH`.
#[cfg(unix)]
fn fake_tools(dir: &Path, names: &[&str]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in names {
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

/// The log of a full disk takes nothing more: what stopped an earlier install does not explain this one.
#[test]
fn an_install_is_explained_by_what_it_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("update.log");
    let e = anyhow::anyhow!("espace disque insuffisant pour la mise à jour (1 Mo libres, 500 Mo nécessaires)");
    let itself = format!("Installation en échec : {e}");
    assert_eq!(why_it_failed(&log, 0, &e), itself, "no log at all");
    let offline = "\n=== a ===\ncurl: (6) Could not resolve host: github.com\n";
    std::fs::write(&log, offline).unwrap();
    assert!(why_it_failed(&log, 0, &e).contains("connexion"));
    let earlier = std::fs::metadata(&log).unwrap().len();
    assert_eq!(why_it_failed(&log, earlier, &e), itself);
    std::fs::write(&log, format!("{offline}\n=== b ===\nerror: No space left on device\n")).unwrap();
    assert!(why_it_failed(&log, earlier, &e).contains("disque est plein"));
    let en = crate::i18n_messages::localize("en", &itself);
    assert_eq!(en, "Installation failed: not enough disk space for the update (1 MB free, 500 MB needed)");
}

#[test]
fn known_install_failures_are_explained() {
    let p = Path::new("/tmp/update.log");
    let ex = |log: &str| explain_failure(log, p);
    // Only the last run counts.
    let old_then_new = "=== a ===\nxcrun: error: invalid active developer path\n\n=== b ===\nerror: No space left on device\n";
    assert!(ex(old_then_new).unwrap().contains("disque est plein"));
    assert!(
        ex("\n=== x ===\nxcrun: error: invalid active developer path (/Library/Developer/CommandLineTools)")
            .unwrap()
            .contains("xcode-select --install")
    );
    assert!(ex("\n=== x ===\nerror: linker `cc` not found").unwrap().contains("build-essential"));
    assert!(ex("\n=== x ===\nPackage webkit2gtk-4.1 was not found in the pkg-config search path.").unwrap().contains("make deps"));
    assert!(ex("\n=== x ===\nerror: package `foo` cannot be built because it requires rustc 1.99").unwrap().contains("rustup update"));
    assert!(
        ex("\n=== x ===\n❌ Node.js v18.2.0 is too old: version 26.13.1 or later is needed (older releases have known vulnerabilities).")
            .unwrap()
            .contains("node@26")
    );
    assert!(ex("\n=== x ===\ncurl: (6) Could not resolve host: github.com").unwrap().contains("connexion"));
    // What curl says when it gives up depends on what it was waiting for.
    for waited in [
        "Operation too slow. Less than 1000 bytes/sec transferred the last 60 seconds",
        "SSL connection timeout",
        "Resolving timed out after 30000 milliseconds",
    ] {
        let said = ex(&format!("\n=== x ===\ncurl: (28) {waited}")).unwrap_or_default();
        assert!(said.contains("connexion"), "{waited}: {said}");
    }
    // The network is there, and its proxy refuses Khairan: a browser may answer it.
    for refused in ["(56) CONNECT tunnel failed, response 407", "(22) The requested URL returned error: 407"] {
        let said = ex(&format!("\n=== x ===\ncurl: {refused}\nfailed to download: made up. Nothing was installed.")).unwrap_or_default();
        assert!(said.contains("proxy") && said.contains("navigateur"), "{refused}: {said}");
    }
    // Without the list or its signature: the connection when it failed, their origin when the release does not have them.
    let missing = "Error: the signature of v2.1.1 is missing from the release: not installing.";
    assert!(ex(&format!("\n=== x ===\ncurl: (28) SSL connection timeout\n{missing}")).unwrap().contains("connexion"));
    let not_there = "curl: (22) The requested URL returned error: 404";
    assert!(ex(&format!("\n=== x ===\n{not_there}\n{missing}")).unwrap().contains("son origine"));
    // A connection that came back does not hide a wrong signature.
    let wrong = "Error: verification failed: SHA256SUMS is not signed by the release key. Nothing was installed.";
    assert!(ex(&format!("\n=== x ===\ncurl: (28) SSL connection timeout\n{wrong}")).unwrap().contains("son origine"));
    assert!(
        ex("\n=== x ===\nError: verification failed: this file does not come from the expected release.")
            .unwrap()
            .contains("rien n'a été installé")
    );
    assert!(ex("\n=== x ===\nError: ssh-keygen is needed to verify the download.").unwrap().contains("openssh-client"));
    assert!(
        ex("\n=== x ===\nError: the signature of v0.8.0 is missing from the release: not installing.")
            .unwrap()
            .contains("rien n'a été installé")
    );
    assert!(ex("\n=== x ===\nError executing command as another user: Not authorized").unwrap().contains("autorisation"));
    let too_old = "système plus récent";
    assert!(
        ex("\n=== x ===\nError: the prebuilt package needs a newer system: glibc 2.35 or later, this one has glibc 2.31.")
            .unwrap()
            .contains(too_old)
    );
    assert!(
        ex("\n=== x ===\nThe following packages have unmet dependencies:\n steno : Depends: libc6 (>= 2.35) but 2.31-0ubuntu9 is to be installed\nE: Unable to correct problems, you have held broken packages.")
            .unwrap()
            .contains(too_old)
    );
    assert!(ex("\n=== x ===\nsomething else broke").is_none());
    // The log path is shown, and every message has an English translation.
    let m = ex("\n=== x ===\nENOSPC").unwrap();
    assert!(m.ends_with("(journal : /tmp/update.log)"), "{m}");
    for (_, fr) in FAILURE_CAUSES {
        let en = crate::i18n_messages::localize("en", &fr.replace("{}", "/tmp/update.log"));
        assert!(en.starts_with("Installation failed: ") && en.ends_with("(log: /tmp/update.log)"), "untranslated: {en}");
    }
}

#[cfg(unix)]
#[test]
fn outils_manquants() {
    use super::explain::tools_blocker;
    let nowhere = std::ffi::OsStr::new("/dossier/inexistant");
    let all = if cfg!(target_os = "macos") { vec!["cargo", "npm", "make"] } else { vec!["cargo", "npm", "make", "pkg-config", "cc"] };
    assert_eq!(missing_tools(nowhere).len(), all.len());
    assert!(missing_tools(nowhere).iter().all(|t| t.contains(": ")), "each tool says how to install it");
    // Tools found in the given PATH only, whatever this machine has installed.
    let d = tempfile::tempdir().unwrap();
    let only_make = fake_tools(&d.path().join("make"), &["make"]);
    let missing = missing_tools(only_make.as_os_str());
    assert_eq!(missing.len(), all.len() - 1, "{missing:?}");
    assert!(missing.iter().all(|t| !t.starts_with("make")), "{missing:?}");
    let everything = fake_tools(&d.path().join("all"), &all);
    assert_eq!(missing_tools(everything.as_os_str()), Vec::<&str>::new());
    let e = tools_blocker(nowhere).unwrap();
    assert!(e.contains("outils manquants") && e.contains("Rust: https://rustup.rs"), "{e}");
}

/// The `PATH` an update built from source runs with (macOS and Linux only).
#[cfg(unix)]
#[test]
fn path_de_compilation() {
    let p = crate::paths::effective_path().to_string_lossy().into_owned();
    assert!(p.split(':').any(|d| d == "/usr/bin"));
    let n = p.split(':').count();
    let uniq: std::collections::HashSet<_> = p.split(':').collect();
    assert_eq!(uniq.len(), n, "pas de doublon ajouté");
}

#[test]
fn embedded_install_script_verifies_the_release() {
    // The in-app update must never install a package without checking the release signature
    // (or, for versions released before signed checksums, its attestation).
    for needle in [
        "ssh-keygen -Y verify",
        "-n steno-release",
        "SHA256SUMS.sig",
        "does not match the signed SHA256SUMS",
        "gh attestation verify",
        "--signer-workflow",
        "--source-ref \"refs/tags/v$VERSION\"",
        "--bundle",
        "local-signing.sh",
    ] {
        assert!(INSTALL_SCRIPT.contains(needle), "install.sh no longer contains {needle}");
    }
}

/// Issue #327: on Linux too, the speech models are downloaded right after the package, so that
/// the first meeting transcribes at once. A failed download does not fail the install.
#[test]
fn install_script_prefetches_the_speech_models_on_linux() {
    let start = INSTALL_SCRIPT.find("if [ \"$OS\" = Linux ]; then").expect("no Linux install branch");
    let linux = &INSTALL_SCRIPT[start..];
    let linux = &linux[..linux.find("exit 0").expect("the Linux branch no longer ends with exit 0")];
    assert!(linux.contains("/usr/bin/khairan-audio"), "the packaged sidecar is not used");
    assert!(linux.contains("--prefetch-models \\\n"), "the models are not downloaded after the package");
    assert!(linux.contains("|| say \"Model download failed"), "a failed download must not fail the install");
}

/// Value of `NAME='…'` (or `NAME=…`) in the install script.
fn install_script_value(name: &str) -> String {
    let start = INSTALL_SCRIPT.find(&format!("\n{name}=")).map(|i| i + name.len() + 2).unwrap_or_else(|| panic!("no {name} in install.sh"));
    let rest = &INSTALL_SCRIPT[start..];
    match rest.strip_prefix('\'') {
        Some(quoted) => quoted[..quoted.find('\'').unwrap_or(0)].to_string(),
        None => rest.lines().next().unwrap_or("").to_string(),
    }
}

#[test]
fn install_script_carries_the_release_keys() {
    // Same keys as the app and the release workflow, and allowed to sign release checksums.
    let keys: Vec<&str> = RELEASE_SIGNERS.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    assert!(!keys.is_empty());
    assert!(keys.iter().all(|k| k.contains("namespaces=\"") && k.contains("steno-release")), "{keys:?}");
    assert_eq!(install_script_value("RELEASE_SIGNERS").lines().collect::<Vec<_>>(), keys, "update RELEASE_SIGNERS in scripts/install.sh");
}

#[test]
fn every_future_release_is_signed() {
    // Versions older than FIRST_SIGNED fall back to the GitHub attestation: the next release
    // must not be one of them.
    let first = install_script_value("FIRST_SIGNED");
    assert!(valid_version(&first), "{first}");
    let mut parts: Vec<u64> = CURRENT.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts[2] += 1;
    let next_patch = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    assert!(!newer(&first, &next_patch), "FIRST_SIGNED {first} is after the next release ({next_patch})");
}

#[test]
fn every_copy_of_the_version_agrees() {
    // scripts/bump-version.sh rewrites the version in each of these files; each one has its own
    // consumer (.deb Version and Steno.app's version: tauri.conf.json; the macOS sidecar's
    // `ready` message: Protocol.swift). One left behind would ship a package whose version
    // disagrees with the app's (#244).
    let json = |text: &str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
    let tauri = json(include_str!("../../../../app/src-tauri/tauri.conf.json"));
    let package = json(include_str!("../../../../app/ui/package.json"));
    let lock = json(include_str!("../../../../app/ui/package-lock.json"));
    let plist = include_str!("../../../../audio/KhairanAudio/Info.plist");
    let plist_version = plist
        .split("<key>CFBundleShortVersionString</key>")
        .nth(1)
        .and_then(|rest| rest.trim_start().strip_prefix("<string>")?.split("</string>").next());
    let swift = include_str!("../../../../audio/KhairanAudio/Sources/KhairanAudioKit/Protocol.swift");
    let swift_version = swift.lines().find_map(|l| l.trim().strip_prefix("static let version = \"")?.strip_suffix('"'));
    let copies = [
        ("app/src-tauri/tauri.conf.json", tauri["version"].as_str()),
        ("app/ui/package.json", package["version"].as_str()),
        ("app/ui/package-lock.json", lock["version"].as_str()),
        ("app/ui/package-lock.json (packages[\"\"])", lock["packages"][""]["version"].as_str()),
        ("audio/KhairanAudio/Info.plist", plist_version),
        ("audio/KhairanAudio/Sources/KhairanAudioKit/Protocol.swift", swift_version),
    ];
    for (file, version) in copies {
        assert_eq!(version, Some(CURRENT), "{file} disagrees with Cargo.toml ({CURRENT}): scripts/bump-version.sh");
    }
}

/// The values given to `key` in a property list, a XcodeGen file or a `project.pbxproj`, without
/// their punctuation. A `$(…)` variable is not a copy.
fn values_of<'a>(file: &'a str, key: &str) -> Vec<&'a str> {
    let mut lines = file.lines();
    let mut values = Vec::new();
    while let Some(line) = lines.next() {
        let Some((_, after)) = line.split_once(key) else { continue };
        // A property list puts the value on the next line; `$(KEY)` is a use of it, not a copy.
        let value = match after.strip_prefix(':').or_else(|| after.strip_prefix(" =")) {
            Some(value) => value,
            None if after == "</key>" => lines.next().unwrap_or(""),
            None => continue,
        };
        let value = value.trim().trim_end_matches(';');
        let value = value.strip_prefix("<string>").and_then(|v| v.strip_suffix("</string>")).unwrap_or(value);
        let value = value.trim_matches('"');
        if !value.starts_with("$(") {
            values.push(value);
        }
    }
    values
}

#[test]
fn every_copy_of_the_version_of_the_phone_and_watch_apps_agrees() {
    // scripts/bump-version.sh rewrites these; the Android and Wear OS apps read Cargo.toml
    // themselves (app/mobile/gen/android/buildSrc). The App Store wants the app, its extensions
    // and the watch's app to have the same version.
    macro_rules! file {
        ($path:literal) => {
            ($path, include_str!(concat!("../../../../app/mobile/", $path)))
        };
    }
    // The Tauri CLI writes the iPhone app's Info.plist again at each build, and says 1.0.0 when
    // the configuration names no version: it does not read `version.workspace = true`.
    let tauri: serde_json::Value = serde_json::from_str(include_str!("../../../../app/mobile/tauri.conf.json")).unwrap();
    assert_eq!(tauri["version"], "../ui/package.json", "app/mobile/tauri.conf.json");
    let ios = ["CFBundleShortVersionString", "CFBundleVersion"];
    let watch = ["MARKETING_VERSION", "CURRENT_PROJECT_VERSION"];
    let copies = [
        (file!("gen/apple/project.yml"), ios, 3),
        (file!("gen/apple/khairan-mobile_iOS/Info.plist"), ios, 1),
        (file!("gen/apple/KhairanIsland/Info.plist"), ios, 1),
        (file!("gen/apple/KhairanShare/Info.plist"), ios, 1),
        (file!("watch/apple/project.yml"), watch, 1),
        (file!("watch/apple/KhairanWatch.xcodeproj/project.pbxproj"), watch, 2),
    ];
    for ((name, text), keys, times) in copies {
        for key in keys {
            assert_eq!(values_of(text, key), vec![CURRENT; times], "app/mobile/{name}, {key}: scripts/bump-version.sh");
        }
    }
}

#[test]
fn install_script_checks_the_glibc_the_package_depends_on() {
    // install.sh refuses, before downloading, a system older than the package's libc6
    // dependency (which the Release workflow checks against the binaries it builds).
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    let depends = conf["bundle"]["linux"]["deb"]["depends"].as_array().unwrap();
    let libc6: Vec<&str> = depends.iter().filter_map(|d| d.as_str()?.strip_prefix("libc6 (>= ")?.strip_suffix(')')).collect();
    assert_eq!(libc6, [install_script_value("MIN_GLIBC").as_str()], "update MIN_GLIBC in scripts/install.sh");
    assert!(INSTALL_SCRIPT.contains("older \"$GLIBC.0\" \"$MIN_GLIBC.0\""), "install.sh no longer checks the glibc");
}

#[test]
fn install_script_checks_the_macos_the_app_needs() {
    // install.sh refuses, before downloading, a macOS older than the app's minimum: the app and
    // its audio sidecar cannot start there.
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    let min = conf["bundle"]["macOS"]["minimumSystemVersion"].as_str().unwrap();
    assert_eq!(install_script_value("MIN_MACOS"), min, "update MIN_MACOS in scripts/install.sh");
    assert!(INSTALL_SCRIPT.contains("older \"$MACOS.0\" \"$MIN_MACOS.0\""), "install.sh no longer checks the macOS version");
}

#[test]
fn committed_main_ruleset_requires_the_aggregate_ci_check() {
    // .github/rulesets/ is the source of truth for the live rulesets (#238, scripts/check-rulesets.sh):
    // the one required check is ci.yml's aggregate job, which waits for every other job (#239).
    let main: serde_json::Value = serde_json::from_str(include_str!("../../../../.github/rulesets/main.json")).unwrap();
    let rules = main["rules"].as_array().unwrap();
    let checks = rules.iter().find(|r| r["type"] == "required_status_checks").unwrap();
    let contexts: Vec<&str> =
        checks["parameters"]["required_status_checks"].as_array().unwrap().iter().map(|c| c["context"].as_str().unwrap()).collect();
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let aggregate = ci.split("\n  ci-ok:\n").nth(1).unwrap().lines().find_map(|l| l.trim().strip_prefix("name: ")).unwrap();
    assert_eq!(contexts, [aggregate], "main.json requires ci.yml's ci-ok job, by its name");
    let types: Vec<&str> = rules.iter().map(|r| r["type"].as_str().unwrap()).collect();
    for rule in ["pull_request", "required_signatures", "required_linear_history", "non_fast_forward", "deletion"] {
        assert!(types.contains(&rule), "main.json lost {rule}");
    }
    let tags: serde_json::Value = serde_json::from_str(include_str!("../../../../.github/rulesets/tags.json")).unwrap();
    assert_eq!(tags["target"], "tag");
    // The 1.2.x bridge branch (D-019) is protected like main: pull request, green CI, signed
    // commits, linear history.
    let bridge: serde_json::Value = serde_json::from_str(include_str!("../../../../.github/rulesets/release-1.2.json")).unwrap();
    assert_eq!(bridge["conditions"]["ref_name"]["include"], serde_json::json!(["refs/heads/release/1.2"]));
    assert_eq!((&bridge["rules"], &bridge["bypass_actors"], &bridge["target"]), (&main["rules"], &main["bypass_actors"], &main["target"]));
}

#[test]
fn release_builds_cannot_write_to_the_release() {
    // Dependencies and their build scripts run in the build jobs: with a write or attestation
    // token there, one could replace a draft's files or create the provenance that
    // sign-release.sh trusts (#899). Only the job that checks out and builds nothing can.
    let release = include_str!("../../../../.github/workflows/release.yml");
    for job in ["macos", "linux", "windows", "handoff"] {
        let body = workflow_job(release, job);
        assert!(body.contains("    permissions:\n      contents: read\n"), "{job} is not read only:\n{body}");
        assert!(!body.contains(": write") && !body.contains("github.token"), "{job} gets a write token:\n{body}");
    }
    for job in ["macos", "linux", "windows"] {
        assert!(workflow_job(release, job).contains("persist-credentials: false"), "{job} keeps the checkout token");
    }
    let attach = workflow_job(release, "attach");
    for forbidden in ["actions/checkout@", "cargo ", "make ", "npm ", "pip "] {
        assert!(!attach.contains(forbidden), "the attach job builds or checks out ({forbidden}):\n{attach}");
    }
    // The dry run checks the hand-over exactly as the release does.
    let collect = |job: &str| {
        let body = workflow_job(release, job);
        let start = body.find("      - uses: actions/download-artifact@").unwrap();
        let end = body.find("| sha256sum --check --strict\n").unwrap();
        body[start..end].to_string()
    };
    assert_eq!(collect("handoff"), collect("attach"));
    assert!(release.contains("--require-hashes --only-binary=:all: -r .github/release-requirements.txt"), "unhashed pip install");
    // What the packages are made of: Cargo.lock, nothing newer.
    let makefile = include_str!("../../../../Makefile");
    let builds: Vec<&str> = makefile.lines().filter(|l| l.contains("tauri build ") || l.contains("cargo build $(CARGO_PROFILE)")).collect();
    assert_eq!(builds.len(), 5, "{builds:?}");
    assert!(builds.iter().all(|l| l.contains("--locked")), "{builds:?}");
    // The Windows job builds the sidecar, the local AI helper and the CLI with make (checked
    // above), and the app itself: that build is locked too.
    let windows = workflow_job(release, "windows").replace("\\\n", " ");
    assert!(windows.contains("make sidecar llm cli PROFILE=release"), "{windows}");
    let builds: Vec<&str> = windows.lines().filter(|l| l.contains("cargo build") || l.contains("tauri build")).collect();
    assert_eq!(builds.len(), 1, "{builds:?}");
    assert!(builds.iter().all(|l| l.contains("--locked")), "{builds:?}");
}

#[test]
fn windows_release_is_off_until_turned_on_and_then_required() {
    // Off by default (#971): no Windows audio sidecar yet (#961), and D-005 asks the pull request
    // that publishes the first Windows package to document it. Once on, nothing is published
    // without it.
    let release = include_str!("../../../../.github/workflows/release.yml");
    let windows = workflow_job(release, "windows");
    assert!(windows.contains("    if: ${{ !cancelled() && vars.WINDOWS_RELEASE == 'true' &&"), "{windows}");
    assert!(!windows.contains("signCommand") && !windows.contains("signtool"), "D-005: unsigned preview");
    assert!(windows.contains("dist/Khairan-$VERSION-windows-x64-setup.exe"), "the asset name install.ps1 and the core download");
    let required = "(needs.windows.result == 'success' || (needs.windows.result == 'skipped' && vars.WINDOWS_RELEASE != 'true'))";
    for job in ["handoff", "attach"] {
        assert!(workflow_job(release, job).contains(required), "{job} must require the Windows package when it is on");
    }
    let complete = workflow_job(release, "draft-complete");
    assert!(
        complete.contains("WINDOWS: ${{ vars.WINDOWS_RELEASE == 'true' }}") && complete.contains("windows-x64-setup.exe"),
        "{complete}"
    );
    let sign = include_str!("../../../../scripts/sign-release.sh");
    assert!(sign.contains("Khairan-$VERSION-windows-x64-setup.exe"), "sign-release.sh signs the Windows installer when the draft has it");
}

#[test]
fn releases_are_x_y_z_only() {
    // No pre-release channel (#245): a suffixed tag (v0.5.0-rc1) must not start a release that
    // the scripts and installers would then refuse, and every script accepts the same versions
    // as `valid_version`.
    let workflow = include_str!("../../../../.github/workflows/release.yml");
    assert!(workflow.contains("tags: [\"v[0-9]+.[0-9]+.[0-9]+\"]"), "release.yml starts for vX.Y.Z tags only");
    assert!(!workflow.contains("--prerelease"), "release.yml drafts no pre-release");
    let x_y_z = r"grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'";
    for (name, script) in [
        ("bump-version.sh", include_str!("../../../../scripts/bump-version.sh")),
        ("sign-release.sh", include_str!("../../../../scripts/sign-release.sh")),
        ("install.sh", INSTALL_SCRIPT),
    ] {
        assert!(script.contains(x_y_z), "{name} checks the version with {x_y_z}");
    }
    assert!(valid_version("0.5.0") && !valid_version("0.5.0-rc1"));
}

/// The `run: |` script of the step named `name` in a workflow, without its indentation.
#[cfg(unix)]
fn workflow_step_script(workflow: &str, name: &str) -> String {
    let step = workflow.split(&format!("      - name: {name}\n")).nth(1).unwrap_or_else(|| panic!("no step named {name}"));
    let script = step.split("        run: |\n").nth(1).unwrap();
    script.lines().take_while(|l| l.is_empty() || l.starts_with("          ")).map(|l| format!("{}\n", l.trim_start())).collect()
}

#[cfg(unix)]
#[test]
fn main_publishes_no_release_below_2_0_0() {
    // D-019: the 1.x bridge (1.2.x) is tagged on release/1.2 and built and signed with that
    // branch's own release.yml and sign-release.sh. main's copies refuse any version below 2.0.0.
    let release = include_str!("../../../../.github/workflows/release.yml");
    let guard = workflow_step_script(release, "Version is 2.0.0 or later (D-019)");
    assert!(workflow_job(release, "release").contains("Version is 2.0.0 or later (D-019)"), "the job that checks the tag runs the guard");
    for (tag, accepted) in
        [("v1.2.1", false), ("v0.9.0", false), ("v1.99.99", false), ("v2.0.0", true), ("v2.1.3", true), ("v10.0.0", true)]
    {
        let out = Command::new("sh").args(["-ec", &guard]).env("GITHUB_REF_NAME", tag).output().unwrap();
        assert_eq!(out.status.success(), accepted, "release.yml, {tag}: {}", String::from_utf8_lossy(&out.stdout));
    }
    // sign-release.sh stops before it fetches or downloads anything.
    let d = tempfile::tempdir().unwrap();
    let script = d.path().join("sign-release.sh");
    std::fs::write(&script, include_str!("../../../../scripts/sign-release.sh")).unwrap();
    for version in ["1.2.1", "v1.2.1", "0.9.0"] {
        let out = Command::new("sh").arg(&script).args([version, "--skip-apple-sign"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && text.contains("below 2.0.0") && text.contains("D-019"), "{version}: {text}");
    }
}

/// Runs scripts/sign-release.sh on a throwaway repository: its own key, `main` moved on after
/// the signed tag v9.9.9, and a fake `gh` that keeps what the script uploads. The installer of
/// the tag trusts the release key, or another one. `windows`: the draft also holds the Windows
/// installer, and the tag's install.ps1 trusts the release key (`Some(true)`) or another one.
/// Returns the script's success, its output, the folder of uploaded files and the installer of
/// the tag.
#[cfg(unix)]
fn run_sign_release(d: &Path, installer_trusts_the_release_key: bool, windows: Option<bool>) -> (bool, String, PathBuf, String) {
    use std::os::unix::fs::PermissionsExt;
    let (src, bin, uploaded) = (d.join("src"), d.join("bin"), d.join("uploaded"));
    for dir in [&src.join("scripts"), &src.join("crates/khairan-core"), &bin, &uploaded] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let signer = |name: &str| {
        let key = d.join(name);
        let made = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&key).status().unwrap();
        assert!(made.success(), "this test needs ssh-keygen (OpenSSH)");
        let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
        format!("publication@test namespaces=\"git,steno-release\" {}", public.trim())
    };
    let (release, other) = (signer("key"), signer("other"));
    let trusted = if installer_trusts_the_release_key { &release } else { &other };
    let installer: String = INSTALL_SCRIPT
        .lines()
        .map(|l| if l.starts_with("RELEASE_SIGNERS=") { format!("RELEASE_SIGNERS='{trusted}'\n") } else { format!("{l}\n") })
        .collect();
    std::fs::write(src.join("scripts/install.sh"), &installer).unwrap();
    let ps1_trusts = if windows.unwrap_or(true) { &release } else { &other };
    let ps1: String = INSTALL_PS1
        .lines()
        .map(|l| if l.starts_with("$ReleaseSigners = ") { format!("$ReleaseSigners = '{ps1_trusts}'\n") } else { format!("{l}\n") })
        .collect();
    std::fs::write(src.join("scripts/install.ps1"), &ps1).unwrap();
    std::fs::write(src.join("scripts/sign-release.sh"), include_str!("../../../../scripts/sign-release.sh")).unwrap();
    std::fs::write(src.join("crates/khairan-core/release-signers"), format!("{release}\n")).unwrap();
    let key = format!("user.signingkey={}", d.join("key").display());
    let g = |args: &[&str]| {
        let identity = ["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];
        let signing = ["-c", "gpg.format=ssh", "-c", "gpg.ssh.program=ssh-keygen", "-c", &key];
        let o = test_git(&src).args(identity).args(signing).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
    };
    g(&["init", "-q", "-b", "main"]);
    g(&["add", "-A"]);
    g(&["commit", "-q", "-m", "9.9.9"]);
    g(&["tag", "-s", "v9.9.9", "-m", "9.9.9"]);
    std::fs::write(src.join("scripts/install.sh"), format!("{installer}# merged after the tag\n")).unwrap();
    g(&["commit", "-q", "-a", "-m", "later"]);
    let clone = d.join("clone");
    assert!(test_git(d).args(["clone", "-q"]).arg(&src).arg(&clone).status().unwrap().success());
    let gh = r#"#!/bin/sh
case "$1 $2" in
  "auth status" | "attestation verify" | "release edit") ;;
  "release view")
    case "$*" in
      *isDraft*) echo true ;;
      *) files="Khairan-9.9.9-macos-arm64.tar.gz khairan_9.9.9_amd64.deb"
         if [ "$FAKE_WINDOWS" = 1 ]; then files="$files Khairan-9.9.9-windows-x64-setup.exe"; fi
         for f in $files; do echo "$f"; echo "$f.sigstore.json"; done ;;
    esac ;;
  "release download")
    while [ $# -gt 0 ]; do case "$1" in -D) dir=$2; shift ;; -p) echo "$2" > "$dir/$2"; shift ;; esac; shift; done ;;
  "release upload") for a in "$@"; do if [ -f "$a" ]; then cp "$a" "$FAKE_UPLOADED/"; fi; done ;;
  *) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
"#;
    std::fs::write(bin.join("gh"), gh).unwrap();
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new("sh")
        .arg(clone.join("scripts/sign-release.sh"))
        .args(["9.9.9", "--yes", "--skip-apple-sign", "--key"])
        .arg(d.join("key"))
        .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))
        .env("FAKE_UPLOADED", &uploaded)
        .env("FAKE_WINDOWS", if windows.is_some() { "1" } else { "0" })
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("SSH_AUTH_SOCK")
        .env_remove("KHAIRAN_RELEASE_KEY")
        .env_remove("STENO_RELEASE_KEY")
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text, uploaded, installer)
}

#[cfg(unix)]
#[test]
fn releases_carry_their_signed_installer() {
    // The installer can come from the release, covered by the offline key, and not only from
    // `main` (#898).
    let d = tempfile::tempdir().unwrap();
    let (ok, text, uploaded, installer) = run_sign_release(d.path(), true, None);
    assert!(ok, "{text}");
    assert_eq!(std::fs::read_to_string(uploaded.join("install.sh")).unwrap(), installer, "the installer of the tag, not of main");
    let sums = std::fs::read_to_string(uploaded.join("SHA256SUMS")).unwrap();
    let listed: Vec<&str> = sums.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    assert_eq!(listed, ["Khairan-9.9.9-macos-arm64.tar.gz", "khairan_9.9.9_amd64.deb", "install.sh"]);
    // The Rust verifier accepts what the release script signed, for checksums only.
    let sig = std::fs::read(uploaded.join("SHA256SUMS.sig")).unwrap();
    let signers = std::fs::read_to_string(d.path().join("src/crates/khairan-core/release-signers")).unwrap();
    assert!(sshsig::verify(&signers, "steno-release", sums.as_bytes(), &sig).is_ok());
    assert!(sshsig::verify(&signers, "git", sums.as_bytes(), &sig).is_err());
    assert!(sshsig::verify(&signers, "steno-release", format!("{sums} ").as_bytes(), &sig).is_err());
    // The keys shown to the maintainer are the installer's, and nothing else of it.
    let shown = text.split("trusts:\n").nth(1).unwrap().split("install.sh, SHA256SUMS").next().unwrap();
    assert!(shown.lines().count() == 1 && shown.contains("ssh-ed25519"), "{shown}");
    // Told before the question: a published release takes no other file.
    assert!(text.contains("are on the draft, without a Windows installer"), "{text}");
}

#[cfg(unix)]
#[test]
fn an_installer_that_could_not_verify_its_release_is_not_published() {
    let d = tempfile::tempdir().unwrap();
    let (ok, text, uploaded, _) = run_sign_release(d.path(), false, None);
    assert!(!ok && text.contains("does not trust this key"), "{text}");
    assert_eq!(std::fs::read_dir(uploaded).unwrap().count(), 0, "{text}");
}

#[cfg(unix)]
#[test]
fn a_windows_installer_on_the_draft_is_signed_with_its_install_script() {
    // While WINDOWS_RELEASE is off the draft has no Windows installer, and nothing changes
    // (tests above). Once it is on, the installer and install.ps1 are listed and signed.
    let d = tempfile::tempdir().unwrap();
    let (ok, text, uploaded, _) = run_sign_release(d.path(), true, Some(true));
    assert!(ok, "{text}");
    let sums = std::fs::read_to_string(uploaded.join("SHA256SUMS")).unwrap();
    let listed: Vec<&str> = sums.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    let expected =
        ["Khairan-9.9.9-macos-arm64.tar.gz", "khairan_9.9.9_amd64.deb", "Khairan-9.9.9-windows-x64-setup.exe", "install.sh", "install.ps1"];
    assert_eq!(listed, expected);
    let ps1 = std::fs::read_to_string(uploaded.join("install.ps1")).unwrap();
    assert!(ps1.contains("function Assert-Release"), "the install.ps1 of the tag");
    assert!(!text.contains("without a Windows installer"), "{text}");
    // An install.ps1 that could not verify the release stops everything.
    let d = tempfile::tempdir().unwrap();
    let (ok, text, uploaded, _) = run_sign_release(d.path(), true, Some(false));
    assert!(!ok && text.contains("the install.ps1 of v9.9.9 does not trust this key"), "{text}");
    assert_eq!(std::fs::read_dir(uploaded).unwrap().count(), 0, "{text}");
}

#[test]
fn workflow_artifacts_expire_within_a_week() {
    // Without `retention-days`, an upload stays 90 days: every pull request's unsigned 30 MB
    // .deb piled up in the repository's artifacts, where it could pass for a release (#251).
    for (name, workflow) in [
        ("ci.yml", include_str!("../../../../.github/workflows/ci.yml")),
        ("release.yml", include_str!("../../../../.github/workflows/release.yml")),
        ("contributors.yml", include_str!("../../../../.github/workflows/contributors.yml")),
    ] {
        // Each step starts with `- `: the upload step runs from its `uses:` line to the next step.
        let steps: Vec<&str> = workflow.split("\n      - ").collect();
        let uploads: Vec<&&str> = steps.iter().filter(|s| s.contains("uses: actions/upload-artifact@")).collect();
        assert!(!uploads.is_empty(), "{name}: no artifact upload found");
        for upload in uploads {
            let days = upload.lines().find_map(|l| l.trim().strip_prefix("retention-days:")).map(|d| d.trim().parse::<u32>());
            assert!(matches!(days, Some(Ok(1..=7))), "{name}: an upload keeps its artifact more than 7 days:\n{upload}");
        }
    }
}

#[test]
fn ci_runs_the_installer_and_requires_every_job() {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    // The one required check (ci-ok) waits for every other job: one missing from its `needs`
    // could fail without blocking the merge.
    let mut jobs: Vec<&str> = ci
        .lines()
        .skip_while(|l| *l != "jobs:")
        .filter_map(|l| l.strip_prefix("  ")?.strip_suffix(':'))
        .filter(|j| !j.starts_with([' ', '#']) && *j != "ci-ok")
        .collect();
    let needs = ci.lines().skip_while(|l| *l != "  ci-ok:").find_map(|l| l.trim().strip_prefix("needs: [")).unwrap();
    let mut needed: Vec<&str> = needs.trim_end_matches(']').split(',').map(str::trim).collect();
    jobs.sort();
    needed.sort();
    assert_eq!(needed, jobs, "ci-ok needs every job");
    // install.sh, served from main to every new user, is run for real when it changes, and a
    // tampered download must install nothing (#259).
    let install = ci.split("\n  install:\n").nth(1).unwrap().split("\n  ci-ok:\n").next().unwrap();
    assert!(install.contains("sh scripts/install.sh 2>&1 | tee"), "as a new user: without a version. {install}");
    assert!(install.contains(r#"grep -q "✅ Khairan $KHAIRAN_TEST_VERSION is installed""#), "{install}");
    assert!(
        install.contains("does not match the signed SHA256SUMS. Nothing was installed.")
            && install.contains(r#"dpkg -s "$P""#)
            && install.contains("for P in khairan steno"),
        "{install}"
    );
    assert!(ci.contains(r"grep -qE '^(scripts/install\.sh|"), "the installer job no longer runs when install.sh changes");
}

#[test]
fn ci_keeps_a_result_for_every_commit_on_main() {
    // GitHub keeps one pending run per concurrency group and cancels the others: with a group
    // per branch, merges close together left commits on main untested (#884).
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let concurrency = ci.split("\nconcurrency:\n").nth(1).unwrap().split("\n\n").next().unwrap();
    assert!(concurrency.contains("group: ci-${{ github.event.pull_request.number || github.sha }}"), "{concurrency}");
    assert!(concurrency.contains("cancel-in-progress: ${{ github.event_name == 'pull_request' }}"), "{concurrency}");
}

/// The `toolchain:` inputs of a workflow, with the job each one is in.
fn workflow_toolchains(workflow: &str) -> Vec<(String, String)> {
    let mut job = String::new();
    let mut found = Vec::new();
    for line in workflow.lines() {
        // Jobs are the two-space-indented keys under `jobs:`.
        if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
            && !name.starts_with([' ', '#'])
        {
            job = name.to_string();
        }
        if let Some(value) = line.trim_start().strip_prefix("toolchain:") {
            let value = value.split(" #").next().unwrap_or(value);
            found.push((job.clone(), value.trim().trim_matches('"').to_string()));
        }
    }
    found
}

#[test]
fn ci_and_releases_build_with_one_pinned_rust() {
    // Not "stable": a new Rust release would bring new warn-by-default lints, which turn every
    // pull request red, and a re-run release job would use another compiler (#257). Every job
    // installs the same exact version (CONTRIBUTING.md says how to bump it), except the MSRV
    // job, which checks the oldest Rust Cargo.toml accepts.
    let ci = workflow_toolchains(include_str!("../../../../.github/workflows/ci.yml"));
    let release = workflow_toolchains(include_str!("../../../../.github/workflows/release.yml"));
    let rust_version =
        include_str!("../../../../Cargo.toml").lines().find_map(|l| l.strip_prefix("rust-version = \"")?.strip_suffix('"')).unwrap();
    let (msrv, pinned): (Vec<_>, Vec<_>) = ci.iter().chain(&release).partition(|(job, _)| job == "msrv");
    assert_eq!(msrv.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), [rust_version], "MSRV job and rust-version in Cargo.toml");
    assert!(pinned.len() >= 6, "{pinned:?}");
    let version = &pinned[0].1;
    let parts: Vec<&str> = version.split('.').collect();
    assert!(parts.len() == 3 && parts.iter().all(|p| p.parse::<u32>().is_ok()), "not an exact X.Y.Z Rust version: {pinned:?}");
    assert!(pinned.iter().all(|(_, v)| v == version), "every CI and release job uses the same Rust: {pinned:?}");
    assert!(!newer(rust_version, version), "pinned Rust {version} is older than the MSRV {rust_version}");
}

#[test]
fn swift_builds_use_the_pinned_fluidaudio() {
    // Package.swift accepts a range of FluidAudio versions: a stale Package.resolved must fail
    // the build, not be silently resolved again to the newest tag of the day (#254).
    let check = "swift package --force-resolved-versions resolve";
    let makefile = include_str!("../../../../Makefile");
    assert!(makefile.contains(&format!("swift-resolved:\n\tcd audio/KhairanAudio && {check}\n")), "Makefile: swift-resolved");
    assert!(
        makefile.contains("ifeq ($(UNAME),Darwin)\nsidecar test-swift: swift-resolved\nendif"),
        "make sidecar (release.yml) skips the check"
    );
    // In CI, before the first `swift build`, which would otherwise re-resolve and rewrite the file.
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let (checked, built) = (ci.find(check), ci.find("run: swift build"));
    assert!(checked.is_some() && checked < built, "ci.yml: the check runs before swift build");
}

#[test]
fn every_workflow_job_has_a_timeout() {
    // Without `timeout-minutes`, GitHub waits 360 minutes: a hung test, sound server or macOS
    // runner would hold the job (and, on a release, the unfinished draft) for six hours (#241).
    let workflows = [
        ("ci.yml", include_str!("../../../../.github/workflows/ci.yml")),
        ("release.yml", include_str!("../../../../.github/workflows/release.yml")),
        ("contributors.yml", include_str!("../../../../.github/workflows/contributors.yml")),
        ("advisories.yml", include_str!("../../../../.github/workflows/advisories.yml")),
        ("assistant.yml", include_str!("../../../../.github/workflows/assistant.yml")),
    ];
    // A new workflow is checked too: listed above, or this fails.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut on_disk: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    on_disk.sort();
    let mut listed: Vec<String> = workflows.iter().map(|(name, _)| name.to_string()).collect();
    listed.sort();
    assert_eq!(listed, on_disk, "every workflow file is listed here");
    for (name, workflow) in workflows {
        let mut jobs: Vec<(String, bool)> = Vec::new();
        let lines = workflow.lines().skip_while(|l| *l != "jobs:").skip(1);
        for line in lines {
            // Jobs are the two-space-indented keys under `jobs:`.
            if let Some(job) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !job.starts_with([' ', '#'])
            {
                jobs.push((job.to_string(), false));
            } else if line.starts_with("    timeout-minutes: ")
                && let Some(last) = jobs.last_mut()
            {
                last.1 = true;
            }
        }
        assert!(!jobs.is_empty(), "{name}: no job found");
        let missing: Vec<&str> = jobs.iter().filter(|(_, timeout)| !timeout).map(|(job, _)| job.as_str()).collect();
        assert!(missing.is_empty(), "{name}: jobs without timeout-minutes: {missing:?}");
    }
}

#[test]
fn only_main_saves_compiled_dependencies() {
    // GitHub keeps 10 GB of caches for the repository and drops the ones used least recently. Each pull request saved its
    // own, up to 2 GB for one job: main's were dropped, and the longest jobs, started from nothing, met their time limit.
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let steps: Vec<&str> = ci.split("\n      - ").filter(|step| step.starts_with("uses: Swatinem/rust-cache@")).collect();
    assert!(!steps.is_empty(), "no Rust cache");
    for step in steps {
        let limited = step.lines().any(|line| line == "          save-if: ${{ github.ref == 'refs/heads/main' }}");
        assert!(limited, "every run saves this cache:\n{step}");
    }
}

/// The body of a workflow job: from its two-space-indented key to the next job.
fn workflow_job<'a>(workflow: &'a str, job: &str) -> &'a str {
    let start = workflow.find(&format!("\n  {job}:\n")).unwrap_or_else(|| panic!("no job {job}")) + 1;
    let rest = &workflow[start..];
    // The next line indented by exactly two spaces (not a comment) starts another job.
    let next_job = rest.match_indices("\n  ").map(|(i, _)| i).find(|&i| !rest[i + 3..].starts_with([' ', '#', '\n']));
    &rest[..next_job.unwrap_or(rest.len())]
}

#[test]
fn macos_ci_job_is_cached_and_builds_debug() {
    // macOS minutes are the dearest and this job was the slowest of the workflow: it rebuilt
    // every dependency and FluidAudio from scratch, in the release profile (#252).
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let macos = workflow_job(ci, "macos");
    assert!(macos.contains("uses: Swatinem/rust-cache@"), "no Rust cache:\n{macos}");
    assert!(macos.contains("cache: npm"), "no npm cache:\n{macos}");
    assert!(macos.contains("uses: actions/cache@") && macos.contains("path: audio/KhairanAudio/.build"), "no SwiftPM cache:\n{macos}");
    assert!(macos.contains("make app PROFILE=debug") && !macos.contains("swift build -c release"), "release build:\n{macos}");
    // Every check the job ran is still there.
    for step in ["swift test", "cargo clippy --workspace --all-targets --locked -- -D warnings"] {
        assert!(macos.contains(step), "{step} is gone:\n{macos}");
    }
    // A release is built from a clean slate: no Rust or SwiftPM cache another run could have filled.
    let release = include_str!("../../../../.github/workflows/release.yml");
    assert!(!release.contains("rust-cache") && !release.contains("actions/cache@"), "release.yml restores a build cache");
    // The Makefile's debug profile is the one CI uses, and it reaches every build of `make app`.
    let makefile = include_str!("../../../../Makefile");
    for line in ["swift build -c $(PROFILE)", "cargo build $(CARGO_PROFILE) -p khairan-llm", "$(if $(filter debug,$(PROFILE)),--debug,)"] {
        assert!(makefile.contains(line), "Makefile: {line} is gone");
    }
}

#[test]
fn ci_drops_the_sherpa_folder_a_restored_cache_emptied() {
    // rust-cache keeps target/sherpa-onnx-prebuilt's folders without their files, which the
    // build script of sherpa-onnx-sys takes for an unpacked library: a lockfile update that
    // ran it again failed to link (#885). The jobs that link the Linux sidecar remove it first.
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    for job in ["linux", "deb"] {
        let body = workflow_job(ci, job);
        let restored = body.find("uses: Swatinem/rust-cache@").expect(job);
        let dropped = body.find("run: rm -rf target/sherpa-onnx-prebuilt\n").expect(job);
        let built = ["run: make deps", "cargo test"].iter().filter_map(|c| body.find(c)).min().expect(job);
        assert!(restored < dropped && dropped < built, "{job}: restore, then remove, then build:\n{body}");
    }
}

/// Local signing script (`make install` and `install.sh` run it on macOS).
const SIGNING_SCRIPT: &str = include_str!("../../../../scripts/local-signing.sh");

#[test]
fn signing_key_is_never_usable_without_a_prompt() {
    // macOS grants Khairan's permissions to any app with its identifier signed with this key:
    // no program may use the key silently, and install.sh never runs an older script that did.
    assert!(!SIGNING_SCRIPT.contains("-T /usr/bin/codesign") && !SIGNING_SCRIPT.contains("security import \"$TMP/identity.p12\" -A"));
    assert!(INSTALL_SCRIPT.contains("if grep -q -- '-T /usr/bin/codesign' \"$TMP/pkg/local-signing.sh\"; then"));
}

/// Runs the signing script with fake `security` and `tccutil` commands: the keychain is a folder
/// of `<label>` files holding the certificate's hash, and every call is logged.
#[cfg(unix)]
fn run_signing_script(dir: &Path) -> (String, String) {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let security = r#"#!/bin/sh
echo "security $*" >> "$FAKE_LOG"
case "$1" in
  find-certificate)
    shift; z=; name=
    while [ $# -gt 0 ]; do case "$1" in -c) name=$2; shift ;; -Z) z=1 ;; esac; shift; done
    for f in "$FAKE_KEYCHAIN"/*; do
      [ -f "$f" ] || continue
      label=$(basename "$f")
      case "$label" in *"$name"*) ;; *) continue ;; esac
      [ -n "$z" ] && echo "SHA-1 hash: $(cat "$f")"
      printf 'keychain: "login"\nattributes:\n    "labl"<blob>="%s"\n' "$label"
    done ;;
  delete-identity)
    for f in "$FAKE_KEYCHAIN"/*; do [ "$(cat "$f")" = "$3" ] && rm "$f"; done ;;
  import)
    echo NEWHASH > "$FAKE_KEYCHAIN/Khairan Local Signing" ;;
esac
exit 0
"#;
    for (name, body) in [("security", security), ("tccutil", "#!/bin/sh\necho \"tccutil $*\" >> \"$FAKE_LOG\"\n")] {
        std::fs::write(bin.join(name), body).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let script = dir.join("local-signing.sh");
    std::fs::write(&script, SIGNING_SCRIPT).unwrap();
    let log = dir.join("log");
    let _ = std::fs::remove_file(&log);
    let out = Command::new("sh")
        .arg(&script)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", dir)
        .env("FAKE_LOG", &log)
        .env("FAKE_KEYCHAIN", dir.join("keychain"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    (String::from_utf8_lossy(&out.stdout).trim().to_string(), std::fs::read_to_string(&log).unwrap_or_default())
}

#[cfg(unix)]
#[test]
fn signing_script_replaces_the_old_identity_once() {
    // The script runs /usr/bin/openssl (present on macOS and Ubuntu): no silent pass without it.
    assert!(Path::new("/usr/bin/openssl").exists(), "this test needs /usr/bin/openssl: sudo apt install openssl");
    let d = tempfile::tempdir().unwrap();
    let keychain = d.path().join("keychain");
    std::fs::create_dir_all(&keychain).unwrap();
    // Identity of an earlier version, which codesign could use without a prompt.
    std::fs::write(keychain.join("Steno Local Signing"), "OLDHASH").unwrap();
    let (id, log) = run_signing_script(d.path());
    assert_eq!(id, "Khairan Local Signing");
    assert!(log.contains("security delete-identity -Z OLDHASH"), "{log}");
    assert!(log.contains("tccutil reset All app.khairan.app"), "{log}");
    let import = log.lines().find(|l| l.starts_with("security import")).unwrap();
    assert!(!import.contains("-T") && !import.contains("-A"), "{import}");
    assert!(!keychain.join("Steno Local Signing").exists());
    // Next install: the new identity is kept, and the permissions are not reset again (its name
    // contains the old one, which a substring lookup would find).
    let (id, log) = run_signing_script(d.path());
    assert_eq!(id, "Khairan Local Signing");
    assert!(!log.contains("delete-identity") && !log.contains("tccutil") && !log.contains("security import"), "{log}");
}

/// Sténo 1.x's identity (imported without `-T`, for the former bundle identifier) is deleted when
/// Khairan's is created, without resetting the permissions of Khairan's identifier.
#[cfg(unix)]
#[test]
fn signing_script_replaces_steno_s_identity() {
    assert!(Path::new("/usr/bin/openssl").exists(), "this test needs /usr/bin/openssl: sudo apt install openssl");
    let d = tempfile::tempdir().unwrap();
    let keychain = d.path().join("keychain");
    std::fs::create_dir_all(&keychain).unwrap();
    std::fs::write(keychain.join("Steno Local Signing 2"), "STENOHASH").unwrap();
    let (id, log) = run_signing_script(d.path());
    assert_eq!(id, "Khairan Local Signing");
    assert!(log.contains("security delete-identity -Z STENOHASH"), "{log}");
    assert!(!log.contains("tccutil"), "{log}");
    assert!(!keychain.join("Steno Local Signing 2").exists());
    assert!(log.lines().any(|l| l.starts_with("security import")), "{log}");
}

#[test]
fn prebuilt_offered_only_for_a_blocked_source_build() {
    // Built here, sources blocked, prebuilt usable: offered (after confirmation).
    assert!(prebuilt_fallback(true, true, true));
    // Sources usable: the normal source update, nothing else to offer.
    assert!(!prebuilt_fallback(true, false, true));
    // No source clone: the prebuilt release is already the normal path.
    assert!(!prebuilt_fallback(false, true, true));
    // No prebuilt release for this computer, or its tools are missing.
    assert!(!prebuilt_fallback(true, true, false));
}

#[test]
fn running_app_folder() {
    assert_eq!(app_dir_of(Path::new("/Applications/Khairan.app/Contents/MacOS/khairan-app")), Some(PathBuf::from("/Applications")));
    assert_eq!(app_dir_of(Path::new("/Applications/Steno.app/Contents/MacOS/steno-app")), Some(PathBuf::from("/Applications")));
    assert_eq!(
        app_dir_of(Path::new("/Users/x/Applications/Steno.app/Contents/MacOS/steno-app")),
        Some(PathBuf::from("/Users/x/Applications"))
    );
    assert_eq!(app_dir_of(Path::new("/home/x/.local/bin/steno")), None);
}

#[test]
fn comparaison_des_versions() {
    assert!(newer("0.2.0", "0.1.0"));
    assert!(newer("v1.0.0", "0.9.9"));
    assert!(newer("0.1.10", "0.1.9"));
    assert!(!newer("0.1.0", "0.1.0"));
    assert!(!newer("0.1.0-beta", "0.1.0"));
    assert!(!newer("0.0.9", "0.1"));
    assert!(!newer("0.3.0-rc1", "0.2.2"), "a published pre-release is never offered");
    assert!(newer("0.2.0", "0.2.0-rc1"), "final version after the installed pre-release");
    assert!(!newer("0.1.9", "0.2.0-rc1"));
}

#[test]
fn strict_version_numbers() {
    for v in ["0.2.2", "1.0.0", "10.20.30"] {
        assert!(valid_version(v), "{v}");
    }
    for v in ["0.2", "0.2.2.1", "0.3.0-rc1", "0.2.2+build", "-0.2.2", "0.2.x", "0..2", "v0.2.2", "0.2.2 ", "0.2.2;x", "１.2.3"] {
        assert!(!valid_version(v), "{v:?}");
    }
}

#[test]
fn official_repository() {
    for u in [
        "https://github.com/NakileSolutions/Steno.git",
        "https://github.com/NakileSolutions/Steno",
        "https://github.com/nakilesolutions/steno/",
        "git@github.com:NakileSolutions/Steno.git",
        "ssh://git@github.com/NakileSolutions/Steno.git",
        "https://moi@github.com/NakileSolutions/Steno.git",
        "ssh://git@ssh.github.com:443/NakileSolutions/Steno.git",
        "ssh://git@github.com:22/NakileSolutions/Steno.git",
        "https://github.com/GetSteno/Steno.git",
        "https://github.com/getsteno/steno",
        "git@github.com:GetSteno/Steno.git",
        "ssh://git@ssh.github.com:443/GetSteno/Steno.git",
        "https://github.com/khairan-app/khairan.git",
        "https://github.com/khairan-app/khairan",
        "git@github.com:khairan-app/khairan.git",
        "ssh://git@ssh.github.com:443/khairan-app/khairan.git",
    ] {
        assert!(official_remote(u), "{u}");
    }
    for u in [
        "https://github.com/autre/Steno.git",
        "https://github.com/NakileSolutions/Steno-fork.git",
        "https://evil.example/NakileSolutions/Steno.git",
        "https://github.com.evil.example/NakileSolutions/Steno.git",
        "git@github.com:NakileSolutions/Steno/../autre.git",
        "https://github.com@evil.example/NakileSolutions/Steno.git",
        "ssh://git@github.com:2222/NakileSolutions/Steno.git",
        "ssh://git@evil.example/NakileSolutions/Steno.git",
        "https://github.com/GetSteno/Steno-Server.git",
        "https://github.com/GetSteno/Steno/../autre.git",
        "/Users/moi/miroir/Steno",
        "",
    ] {
        assert!(!official_remote(u), "{u}");
    }
}

/// A clone of the repository Khairan lived in up to 1.0.1 moves to GetSteno with the same
/// protocol, user, port and suffix (D-010); any other address stays as it is.
#[test]
fn a_clone_of_the_legacy_repository_moves_to_khairan() {
    for (old, new) in [
        ("https://github.com/NakileSolutions/Steno.git", "https://github.com/khairan-app/khairan.git"),
        ("https://github.com/nakilesolutions/steno/", "https://github.com/khairan-app/khairan/"),
        ("  git@github.com:NakileSolutions/Steno\n", "git@github.com:khairan-app/khairan"),
        ("https://moi@github.com/NakileSolutions/Steno", "https://moi@github.com/khairan-app/khairan"),
        ("ssh://git@ssh.github.com:443/NakileSolutions/Steno.git", "ssh://git@ssh.github.com:443/khairan-app/khairan.git"),
        ("https://github.com/GetSteno/Steno.git", "https://github.com/khairan-app/khairan.git"),
        ("git@github.com:GetSteno/Steno.git", "git@github.com:khairan-app/khairan.git"),
    ] {
        assert_eq!(moved_remote(old).as_deref(), Some(new), "{old}");
        assert!(official_remote(new), "{new}");
    }
    for same in [
        "https://github.com/khairan-app/khairan.git",
        "https://github.com/NakileSolutions/Steno-fork.git",
        "https://evil.example/NakileSolutions/Steno.git",
        "/Users/moi/miroir/Steno",
        "",
    ] {
        assert_eq!(moved_remote(same), None, "{same}");
    }
}

/// A bare repository at `dir` with one commit on `main` and the tag `tag`.
fn bare_with_tag(dir: &Path, tag: &str) {
    let work = dir.with_extension("work");
    let g = |d: &Path, args: &[&str]| {
        let o = test_git(d).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
    };
    std::fs::create_dir_all(&work).unwrap();
    g(&work, &["init", "-q", "-b", "main"]);
    g(&work, &["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", tag]);
    g(&work, &["tag", tag]);
    g(&work, &["clone", "-q", "--bare", work.to_str().unwrap(), dir.to_str().unwrap()]);
}

/// A clone whose `origin` is `url`; `insteadOf` rules send `https://github.com/<owner>/` and
/// `git@github.com:<owner>/` to the folder `<root>/<owner>/`, which holds `Steno.git` or nothing.
fn clone_following(root: &Path, url: &str) -> PathBuf {
    let clone = root.join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    let g = |args: &[&str]| {
        let o = test_git(&clone).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
    };
    g(&["init", "-q", "-b", "main"]);
    g(&["remote", "add", "origin", url]);
    // `file:///C:/…` on Windows, `file:///tmp/…` elsewhere.
    let root_url = root.display().to_string().replace('\\', "/");
    let root_url = format!("file://{}{root_url}", if root_url.starts_with('/') { "" } else { "/" });
    for owner in ["NakileSolutions", "GetSteno", "khairan-app"] {
        std::fs::create_dir_all(root.join(owner)).unwrap();
        let base = format!("url.{root_url}/{owner}/.insteadOf");
        g(&["config", "--add", &base, &format!("https://github.com/{owner}/")]);
        g(&["config", "--add", &base, &format!("git@github.com:{owner}/")]);
    }
    clone
}

fn tags(dir: &Path) -> String {
    String::from_utf8(test_git(dir).args(["tag", "--list"]).output().unwrap().stdout).unwrap().trim().to_string()
}

fn origin(dir: &Path) -> String {
    git(dir, &["config", "--get", "remote.origin.url"]).unwrap()
}

#[test]
fn an_update_moves_the_legacy_origin_to_khairan() {
    let d = tempfile::tempdir().unwrap();
    bare_with_tag(&d.path().join("GetSteno/Steno.git"), "v1.2.0");
    bare_with_tag(&d.path().join("khairan-app/khairan.git"), "v1.3.0");
    let (old, new) = ("https://github.com/GetSteno/Steno.git", "https://github.com/khairan-app/khairan.git");
    let clone = clone_following(d.path(), old);
    let log_path = d.path().join("update.log");
    let mut log = std::fs::File::create(&log_path).unwrap();
    fetch_origin(&clone, &mut log).unwrap();
    assert_eq!(origin(&clone), new);
    assert_eq!(tags(&clone), "v1.3.0", "fetched from the new repository");
    assert!(std::fs::read_to_string(&log_path).unwrap().contains(&format!("origin : {old} → {new}")));
    // Moved once: the next update fetches the new repository directly.
    fetch_origin(&clone, &mut log).unwrap();
    assert_eq!(origin(&clone), new);
}

#[test]
fn before_the_move_the_legacy_origin_is_kept() {
    let d = tempfile::tempdir().unwrap();
    // GetSteno/Steno does not exist yet.
    bare_with_tag(&d.path().join("NakileSolutions/Steno.git"), "v1.0.1");
    let old = "git@github.com:NakileSolutions/Steno.git";
    let clone = clone_following(d.path(), old);
    let log_path = d.path().join("update.log");
    let mut log = std::fs::File::create(&log_path).unwrap();
    fetch_origin(&clone, &mut log).unwrap();
    assert_eq!(origin(&clone), old, "origin put back as it was");
    assert_eq!(tags(&clone), "v1.0.1", "fetched from the legacy repository");
    assert!(std::fs::read_to_string(&log_path).unwrap().contains(&format!("origin reste {old}")));
}

#[test]
fn lecture_de_la_derniere_version() {
    let r = parse_release(r#"{"tag_name":"v0.2.0","html_url":"https://github.com/x/y/releases/tag/v0.2.0","body":"- Nouveautés","published_at":"2026-12-01T10:00:00Z","assets":[{"name":"Khairan-0.2.0-windows-x64-setup.exe"}]}"#)
        .unwrap()
        .unwrap();
    assert_eq!(r.tag_name, "v0.2.0");
    assert!(parse_release(r#"{"tag_name":"v0.3.0-rc1","prerelease":true}"#).unwrap().is_none());
    assert!(parse_release("pas du json").is_err());
}

/// The interface only gets a release page that is an https link to this repository's releases.
#[test]
fn only_the_repository_s_release_pages_are_linked() {
    let page = format!("https://github.com/{REPO}/releases/tag/v0.9.0");
    assert_eq!(release_page(&page).as_deref(), Some(page.as_str()));
    let upper = format!("HTTPS://GitHub.com/{REPO}/releases/tag/v0.9.0");
    assert_eq!(release_page(&upper).as_deref(), Some(upper.as_str()));
    let legacy = format!("https://github.com/{LEGACY_REPO}/releases/tag/v1.0.1");
    assert_eq!(release_page(&legacy).as_deref(), Some(legacy.as_str()), "the page of the bridge release (D-010)");
    let base = format!("https://github.com/{REPO}/releases/tag/");
    let at_limit = format!("{base}{}", "9".repeat(MAX_RELEASE_URL_BYTES - base.len()));
    assert_eq!(release_page(&at_limit).as_deref(), Some(at_limit.as_str()));
    for bad in [
        format!("{at_limit}9"),
        format!("http://github.com/{REPO}/releases/tag/v0.9.0"),
        format!("https://github.com.example.test/{REPO}/releases/tag/v0.9.0"),
        format!("https://example.test/{REPO}/releases/tag/v0.9.0"),
        format!("https://user@github.com/{REPO}/releases/tag/v0.9.0"),
        format!("https://github.com:8443/{REPO}/releases/tag/v0.9.0"),
        "https://github.com/someone/else/releases/tag/v0.9.0".to_string(),
        format!("https://github.com/{REPO}/archive/v0.9.0.zip"),
        format!("https://github.com/{REPO}/releases/tag/v0.9.0 x"),
        format!("javascript://github.com/{REPO}/releases/%0Aalert(1)"),
        String::new(),
    ] {
        assert_eq!(release_page(&bad), None, "{bad}");
    }
}

#[test]
fn release_notes_and_date_are_checked_before_they_are_shown() {
    assert_eq!(release_notes("## Nouveautés\r\n- Export\u{1b}[2J\u{0}\n\n").as_deref(), Some("## Nouveautés\n- Export[2J"));
    assert_eq!(release_notes(" \r\n\t"), None);
    let at = "é".repeat(MAX_RELEASE_NOTES_CHARS);
    assert_eq!(release_notes(&at).as_deref(), Some(at.as_str()));
    assert_eq!(release_notes(&format!("{at}é")).as_deref(), Some(at.as_str()), "cut, never refused");
    for kept in ["2026-12-01T10:00:00Z", "2026-12-01T11:00:00+01:00"] {
        assert_eq!(release_date(kept).as_deref(), Some(kept));
    }
    let long = format!("2026-12-01T10:00:00.{}Z", "1".repeat(MAX_RELEASE_DATE_BYTES));
    for bad in ["", "hier", "2026-12-01", "2026-12-01T10:00:00", "2026-12-01T10:00:00Z\n<b>", long.as_str()] {
        assert_eq!(release_date(bad), None, "{bad:?}");
    }
}

#[test]
fn sources_modifiees_ou_autre_branche() {
    // The git checks alone: the build tools installed on this machine play no part.
    let d = tempfile::tempdir().unwrap();
    let g = |args: &[&str]| {
        let o = test_git(d.path()).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
    };
    g(&["init", "-q", "-b", "main"]);
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "x"]);
    std::fs::write(d.path().join("Makefile"), "all:\n").unwrap();
    assert!(sources_blocker(d.path()).unwrap().contains("origin"), "no remote: install impossible");
    g(&["remote", "add", "origin", "https://github.com/NakileSolutions/Steno.git"]);
    assert!(sources_blocker(d.path()).is_none(), "fichier non suivi : sans effet");
    g(&["add", "Makefile"]);
    assert!(sources_blocker(d.path()).unwrap().contains("modifications locales"));
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "m"]);
    g(&["checkout", "-q", "-b", "essai"]);
    assert!(sources_blocker(d.path()).unwrap().contains("essai"));
    assert!(install_blocker(None).is_some());
    g(&["checkout", "-q", "main"]);
    g(&["remote", "set-url", "origin", "https://github.com/quelquun/Steno.git"]);
    assert!(sources_blocker(d.path()).unwrap().contains("dépôt officiel"));
    g(&["remote", "set-url", "origin", "https://github.com/NakileSolutions/Steno.git"]);
    assert!(sources_blocker(d.path()).is_none());
}

/// Writes a tag object (raw bytes) into `repo` and points `refs/tags/<name>` at it.
fn write_tag(repo: &Path, name: &str, object: &[u8]) {
    use std::io::Write;
    let mut mk = test_git(repo)
        .args(["hash-object", "-t", "tag", "-w", "--stdin", "--literally"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    mk.stdin.take().unwrap().write_all(object).unwrap();
    let sha = String::from_utf8_lossy(&mk.wait_with_output().unwrap().stdout).trim().to_string();
    assert!(test_git(repo).args(["update-ref", &format!("refs/tags/{name}"), &sha]).status().unwrap().success());
}

/// Tag object `name` on `commit`, signed the way `git tag -s` signs with an SSH key: the
/// signature (namespace `namespace`) of the object so far, appended to it.
fn ssh_signed_tag(commit: &str, name: &str, key: &TestKey, namespace: &str) -> Vec<u8> {
    let payload = format!("object {commit}\ntype commit\ntag {name}\ntagger t <publication@test> 1795000000 +0100\n\nsigné\n");
    format!("{payload}{}", key.sign(namespace, payload.as_bytes())).into_bytes()
}

/// Test repository with tags signed by a throwaway SSH key (signed in Rust: no `ssh-keygen`).
fn signed_repo() -> (tempfile::TempDir, String) {
    let d = tempfile::tempdir().unwrap();
    let key = TestKey::new(1);
    let pubkey = key.public();
    let repo = d.path().join("depot");
    std::fs::create_dir_all(&repo).unwrap();
    let g = |args: &[&str]| {
        let o = test_git(&repo).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    g(&["init", "-q", "-b", "main"]);
    let id = ["-c", "user.email=publication@test", "-c", "user.name=t", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"];
    std::fs::write(repo.join("Cargo.toml"), "[workspace.package]\nversion = \"9.9.9\"\n").unwrap();
    g(&["add", "Cargo.toml"]);
    g(&[&id[..], &["commit", "-q", "-m", "x"]].concat());
    let commit = g(&["rev-parse", "HEAD"]);
    for name in ["v9.9.9", "v0.1.0"] {
        write_tag(&repo, name, &ssh_signed_tag(&commit, name, &key, "git"));
    }
    g(&[&id[..], &["tag", "-a", "v9.9.8", "-m", "annoté sans signature"]].concat());
    g(&[&id[..], &["tag", "v9.9.7"]].concat());
    // Old signed tag (v0.1.0) published again under another name.
    let old = g(&["rev-parse", "refs/tags/v0.1.0"]);
    g(&["update-ref", "refs/tags/v9.9.6", &old]);
    // Fake SSH block in the message, final signature of another type.
    let forged = format!(
        "object {commit}\ntype commit\ntag v9.9.5\ntagger t <publication@test> 1795000000 +0100\n\n\
         -----BEGIN SSH SIGNATURE-----\nZmF1eA==\n-----END SSH SIGNATURE-----\n\
         -----BEGIN PGP SIGNATURE-----\nZmF1eA==\n-----END PGP SIGNATURE-----\n"
    );
    write_tag(&repo, "v9.9.5", forged.as_bytes());
    // Real SSH signature followed by a PGP block: the last block is the signature, refused.
    let good = ssh_signed_tag(&commit, "v9.9.4", &key, "git");
    write_tag(&repo, "v9.9.4", &[&good[..], b"-----BEGIN PGP SIGNATURE-----\nZmF1eA==\n-----END PGP SIGNATURE-----\n"].concat());
    // Signed for checksums (namespace steno-release), not for tags.
    write_tag(&repo, "v9.9.3", &ssh_signed_tag(&commit, "v9.9.3", &key, "steno-release"));
    // Message changed after signing.
    write_tag(
        &repo,
        "v9.9.2",
        &String::from_utf8(ssh_signed_tag(&commit, "v9.9.2", &key, "git")).unwrap().replacen("signé", "signe", 1).into_bytes(),
    );
    // Signed by another key.
    write_tag(&repo, "v9.9.1", &ssh_signed_tag(&commit, "v9.9.1", &TestKey::new(2), "git"));
    // Text after the signature.
    write_tag(&repo, "v9.8.9", &[&ssh_signed_tag(&commit, "v9.8.9", &key, "git")[..], b"after\n"].concat());
    let signers = format!("publication@test namespaces=\"git\" {}", pubkey.trim());
    (d, signers)
}

#[test]
fn tag_signed_by_a_release_key() {
    let (d, signers) = signed_repo();
    let repo = d.path().join("depot");
    let ok = verify_tag(&repo, "v9.9.9", &signers).unwrap();
    assert!(ok.starts_with("Good \"git\" signature for publication@test with ED25519 key SHA256:"), "{ok}");
    for tag in ["v9.9.4", "v9.9.3", "v9.9.2", "v9.9.1", "v9.8.9"] {
        assert!(verify_tag(&repo, tag, &signers).is_err(), "{tag}");
    }
    let only_checksums = signers.replace("namespaces=\"git\"", "namespaces=\"steno-release\"");
    assert!(verify_tag(&repo, "v9.9.9", &only_checksums).unwrap_err().to_string().contains("aucune clé"));
    assert!(verify_tag(&repo, "v9.9.8", &signers).unwrap_err().to_string().contains("signé"));
    assert!(verify_tag(&repo, "v9.9.7", &signers).unwrap_err().to_string().contains("n'est pas signé"));
    assert!(verify_tag(&repo, "v9.9.9", RELEASE_SIGNERS).is_err(), "key unknown to Khairan: refused");
    assert!(verify_tag(&repo, "v0.0.0", &signers).is_err());
    let e = verify_tag(&repo, "v9.9.6", &signers).unwrap_err().to_string();
    assert!(e.contains("renommé"), "old signed tag published again under another name: {e}");
    assert!(verify_tag(&repo, "v9.9.5", &signers).is_err(), "faux bloc SSH, signature finale PGP");
}

#[test]
fn real_version_tag_verified() {
    // The embedded key against a real published tag. A clone has the tags; CI fetches this one
    // (ci.yml), and so must a clone made without tags.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(
        git(&root, &["cat-file", "-t", "refs/tags/v0.2.2"]).ok().as_deref(),
        Some("tag"),
        "the release tag v0.2.2 is missing from this clone: git fetch --no-tags origin tag v0.2.2"
    );
    if let Err(e) = verify_tag(&root, "v0.2.2", RELEASE_SIGNERS) {
        panic!("{e:#}");
    }
}

#[test]
fn macos_app_is_signed_with_the_hardened_runtime() {
    // Without it, any program of the user could inject code into Steno.app and use its
    // permissions (#900). Every place that signs the app asks for it, with the entitlements.
    let entitlements = include_str!("../../../../app/src-tauri/macos/Khairan.entitlements");
    let keys: Vec<&str> = entitlements.lines().filter_map(|l| l.trim().strip_prefix("<key>")?.strip_suffix("</key>")).collect();
    assert_eq!(keys, ["com.apple.security.device.audio-input", "com.apple.security.personal-information.calendars"]);
    let makefile = include_str!("../../../../Makefile");
    assert!(makefile.contains("CODESIGN_HARDENED := --options runtime --entitlements app/src-tauri/macos/Khairan.entitlements"));
    let signs: Vec<&str> = makefile.lines().filter(|l| l.contains("codesign --force")).collect();
    assert!(!signs.is_empty() && signs.iter().all(|l| l.contains("$(CODESIGN_HARDENED)")), "{signs:?}");
    assert!(INSTALL_SCRIPT.contains(r#"set -- --options runtime --entitlements "$TMP/pkg/Khairan.entitlements""#));
    let signs: Vec<&str> = INSTALL_SCRIPT.lines().filter(|l| l.contains("codesign --force")).collect();
    assert!(!signs.is_empty() && signs.iter().all(|l| l.contains(r#""$@""#)), "{signs:?}");
    // The package carries the entitlements the installer signs with.
    let release = include_str!("../../../../.github/workflows/release.yml");
    assert!(release.contains("cp app/src-tauri/macos/Khairan.entitlements dist/pkg/"));
    assert!(release.contains("khairan local-signing.sh Khairan.entitlements LICENSE NOTICE.md"));
}

#[test]
fn release_key_fingerprint() {
    for namespace in ["git", "steno-release"] {
        assert_eq!(sshsig::allowed_fingerprints(RELEASE_SIGNERS, namespace), ["SHA256:cVy45Aj++geRYY+SECDc0QWkd3WQQ6H+nBMPjKV9+PY"]);
    }
    assert!(sshsig::allowed_fingerprints("# comment only\n", "git").is_empty());
}

#[test]
fn version_commit_checked() {
    let (d, _) = signed_repo();
    let repo = d.path().join("depot");
    let g = |args: &[&str]| {
        let o = test_git(&repo).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let oid = g(&["rev-parse", "HEAD"]);
    // No remote main: refused.
    assert!(check_release_commit(&repo, "9.9.9", &oid, false).unwrap_err().to_string().contains("main"));
    g(&["update-ref", "refs/remotes/origin/main", &oid]);
    // Already on this commit: neither a downgrade nor an endless rebuild.
    assert!(check_release_commit(&repo, "9.9.9", &oid, false).unwrap_err().to_string().contains("déjà"));
    // Unless the build of this very commit did not finish: it may be built again.
    assert!(check_release_commit(&repo, "9.9.9", &oid, true).is_ok());
    assert!(check_release_commit(&repo, "9.9.8", &oid, true).unwrap_err().to_string().contains("version"));
    g(&["checkout", "-q", "--orphan", "autre"]);
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "y"]);
    assert!(check_release_commit(&repo, "9.9.9", &oid, false).is_ok());
    assert!(
        check_release_commit(&repo, "9.9.8", &oid, false).unwrap_err().to_string().contains("version"),
        "Cargo.toml at another version"
    );
    // A `version = …` line outside [workspace.package] does not count.
    std::fs::write(repo.join("Cargo.toml"), "[workspace.package]\nversion = \"1.0.0\"\n[dependencies.x]\nversion = \"9.9.7\"\n").unwrap();
    g(&["add", "Cargo.toml"]);
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "z"]);
    let other = g(&["rev-parse", "HEAD"]);
    g(&["update-ref", "refs/remotes/origin/main", &other]);
    g(&["checkout", "-q", "--orphan", "encore"]);
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "w"]);
    assert!(check_release_commit(&repo, "9.9.7", &other, false).is_err());
    // Sources past the release commit: an unfinished build does not allow going back to it.
    g(&["checkout", "-q", "--detach", &other]);
    g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "v"]);
    assert!(check_release_commit(&repo, "1.0.0", &other, true).unwrap_err().to_string().contains("déjà"));
    g(&["checkout", "-q", "encore"]);
    assert!(check_release_commit(&repo, "1.0.0", &other, false).is_ok());
}

#[test]
fn retry_after_a_failed_build_builds_the_release_again() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("depot");
    std::fs::create_dir_all(&repo).unwrap();
    let g = |args: &[&str]| {
        let o = test_git(&repo).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let commit = |msg: &str| g(&["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", msg]);
    g(&["init", "-q", "-b", "main"]);
    // `make install` fails until the file `ok` exists next to the clone (a full disk, freed later).
    std::fs::write(repo.join("Makefile"), "install:\n\ttest -f ../ok\n").unwrap();
    std::fs::write(repo.join("Cargo.toml"), "[workspace.package]\nversion = \"9.9.8\"\n").unwrap();
    g(&["add", "Makefile", "Cargo.toml"]);
    commit("9.9.8");
    let old = g(&["rev-parse", "HEAD"]);
    std::fs::write(repo.join("Cargo.toml"), "[workspace.package]\nversion = \"9.9.9\"\n").unwrap();
    g(&["add", "Cargo.toml"]);
    commit("9.9.9");
    let oid = g(&["rev-parse", "HEAD"]);
    g(&["update-ref", "refs/remotes/origin/main", &oid]);
    g(&["reset", "-q", "--hard", &old]);
    let log = d.path().join("update.log");
    let mut f = std::fs::File::create(&log).unwrap();

    let e = build_release(&repo, "v9.9.9", &oid, &mut f, &log).unwrap_err().to_string();
    assert!(e.contains("make install"), "{e}");
    assert_eq!(g(&["rev-parse", "HEAD"]), oid, "the clone stays on the release commit");
    // The cause is fixed: the retry builds the same release instead of being refused.
    std::fs::write(d.path().join("ok"), "").unwrap();
    build_release(&repo, "v9.9.9", &oid, &mut f, &log).unwrap();
    assert!(std::fs::read_to_string(&log).unwrap().contains("did not finish"));
    // Once built, the same version is not rebuilt.
    let e = build_release(&repo, "v9.9.9", &oid, &mut f, &log).unwrap_err().to_string();
    assert!(e.contains("déjà"), "{e}");

    // Detached sources: same on retry.
    std::fs::remove_file(d.path().join("ok")).unwrap();
    g(&["checkout", "-q", "--detach", &old]);
    assert!(build_release(&repo, "v9.9.9", &oid, &mut f, &log).is_err());
    std::fs::write(d.path().join("ok"), "").unwrap();
    build_release(&repo, "v9.9.9", &oid, &mut f, &log).unwrap();
    assert_eq!(g(&["rev-parse", "HEAD"]), oid);
}

#[tokio::test]
async fn refused_install_does_not_stay_stuck() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    {
        let mut u = inner.update.lock().unwrap();
        u.latest = Some("9.9.9".into());
        u.available = true;
        u.state = "idle".into();
        u.message = None;
    }
    let m = crate::model::Meeting {
        id: "m".into(),
        title: None,
        title_source: None,
        started_at: crate::now_iso(),
        ended_at: None,
        status: "live".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    };
    inner.db.insert_meeting(&m).unwrap();
    let e = install(inner.clone(), false).await.unwrap_err().to_string();
    assert!(e.contains("réunion est en cours"), "{e}");
    let st = inner.update_status();
    assert_eq!(st.state, "idle", "state restored after the refusal");
    assert_eq!(st.message, None);
    inner.update.lock().unwrap().state = "installing".into();
    assert!(install(inner.clone(), false).await.unwrap_err().to_string().contains("déjà en cours"));
    {
        let mut u = inner.update.lock().unwrap();
        u.state = "idle".into();
        u.latest = Some("9.9.9-rc1".into());
    }
    assert!(install(inner.clone(), false).await.unwrap_err().to_string().contains("version invalide"));
    assert_eq!(inner.update_status().state, "idle");
    core.shutdown();
}

/// Announced on Windows, a release without its installer could only fail to install.
#[test]
fn a_release_without_the_windows_installer_does_not_count_on_windows() {
    let holding =
        |files: &[&str]| Release { assets: files.iter().map(|name| Asset { name: name.to_string() }).collect(), ..release("v2.0.0") };
    let others = ["SHA256SUMS", "Khairan-2.0.0-macos-arm64.tar.gz", "khairan_2.0.0_amd64.deb"];
    assert!(!made_for(&holding(&others), true));
    assert!(made_for(&holding(&others), false), "macOS and Linux do not ask for it");
    assert!(!made_for(&holding(&["Khairan-1.9.0-windows-x64-setup.exe"]), true), "that of another version");
    assert!(made_for(&holding(&["SHA256SUMS", "Khairan-2.0.0-windows-x64-setup.exe"]), true));
}

#[test]
fn a_check_that_cannot_reach_github_says_why() {
    let e = read_answer(false, b"\nhttps://api.github.com/\n000", b"curl: (6) Could not resolve host: api.github.com\n").err().unwrap();
    assert_eq!(e.to_string(), "GitHub injoignable : curl: (6) Could not resolve host: api.github.com");
    let answered = |status: &str| read_answer(true, format!("{{}}\nhttps://api.github.com/\n{status}").as_bytes(), b"").unwrap().found();
    assert_eq!(answered("503").err().unwrap().to_string(), "GitHub a répondu 503");
    assert!(answered("404").unwrap().is_none(), "no release published");
}

/// What GitHub answers at `address`, once it was led there.
fn answer(status: &str, address: &str, body: &str) -> Answer {
    read_answer(true, format!("{body}\n{address}\n{status}").as_bytes(), b"").unwrap()
}

/// What GitHub's API answers beyond sixty requests an hour from one address without an account.
const OVER_THE_LIMIT: &str = r#"{"message":"API rate limit exceeded for 203.0.113.7. (But here's the good news: ...)"}"#;

#[test]
fn a_check_refused_by_the_limit_of_github_says_when_to_try_again() {
    for status in ["403", "429"] {
        let why = answer(status, "https://api.github.com/", OVER_THE_LIMIT).found().err().unwrap().to_string();
        assert_eq!(why, "GitHub n'accepte qu'un nombre limité de demandes par heure depuis un même réseau. Réessayez dans une heure.");
        assert_eq!(
            crate::i18n_messages::localize("en", &why),
            "GitHub only takes a limited number of requests an hour from one network. Try again in an hour."
        );
    }
    // That of a web filter, which no hour changes.
    assert_eq!(answer("403", "https://api.github.com/", "<html>Blocked</html>").found().err().unwrap().to_string(), "GitHub a répondu 403");
}

/// A whole company may have one address on the Internet: without this, its computers would seldom be told of a new version.
#[test]
fn a_check_that_the_api_refuses_for_its_limit_reads_the_page_of_the_release() {
    let latest = |leads_to: &'static str, files: &'static str| {
        move |url: &str| {
            Ok(match url {
                "https://api.github.com/repos/made/up/releases/latest" => answer("403", url, OVER_THE_LIMIT),
                "https://github.com/made/up/releases/latest" => answer("200", leads_to, "<html>\nThe page\n</html>"),
                "https://github.com/made/up/releases/download/v9.9.9/SHA256SUMS" => answer("200", "https://made.example/up", files),
                _ => panic!("{url}"),
            })
        }
    };
    let page = "https://github.com/made/up/releases/tag/v9.9.9";
    let files = "3eaa  Khairan-9.9.9-macos-arm64.dmg\n3f79  Khairan-9.9.9-windows-x64-setup.exe\n";
    for on_windows in [false, true] {
        let found = latest_of("made/up", on_windows, latest(page, files)).unwrap().unwrap();
        assert_eq!((found.tag_name.as_str(), found.html_url.as_deref()), ("v9.9.9", Some(page)));
        assert!(found.body.is_none() && found.published_at.is_none(), "only the API has them: the interface gives the link");
        // No release: the page is that of the releases.
        assert!(latest_of("made/up", on_windows, latest("https://github.com/made/up/releases", files)).unwrap().is_none());
        // Nor one whose name is not a version.
        assert!(latest_of("made/up", on_windows, latest("https://github.com/made/up/releases/tag/models-1", files)).unwrap().is_none());
    }
    // One without the Windows installer is announced to the others only, as with the API.
    let others = "3eaa  Khairan-9.9.9-macos-arm64.dmg\n";
    assert!(latest_of("made/up", true, latest(page, others)).unwrap().is_none());
    assert!(latest_of("made/up", false, latest(page, others)).unwrap().is_some());
}

/// The page refused too: said as such, and nothing passes for « no new version ».
#[test]
fn a_check_that_the_api_and_the_page_refuse_says_why() {
    let refused = |by_the_page: &'static str| {
        move |url: &str| {
            Ok(if url.starts_with("https://api.github.com/") {
                answer("403", url, OVER_THE_LIMIT)
            } else {
                answer(by_the_page, url, "<html>\nNo\n</html>")
            })
        }
    };
    let why = |status| latest_of("made/up", false, refused(status)).unwrap_err().to_string();
    assert!(why("429").starts_with("GitHub n'accepte qu'un nombre limité de demandes par heure"), "{}", why("429"));
    assert_eq!(why("403"), "GitHub a répondu 403");
}

/// Asks a site of this test, which has no certificate, with the system's `curl`.
fn asked_for_real(url: &str) -> Result<Answer> {
    let mut curl = crate::paths::command(crate::paths::resolve_program("curl").unwrap());
    curl.args(ask_args(url).into_iter().map(|a| if a == "=https" { "=http" } else { a })).env_remove("http_proxy");
    let out = curl.output().unwrap();
    read_answer(out.status.success(), &out.stdout, &out.stderr)
}

/// Where GitHub leads, whatever the page holds.
#[test]
fn curl_tells_the_address_that_answered() {
    let site = site_of_releases(REPO);
    let led_to = asked_for_real(&format!("{site}/{REPO}/releases/latest")).unwrap();
    assert_eq!((led_to.status.as_str(), led_to.address), ("200", format!("{site}/{REPO}/releases/tag/v9.9.9")));
}

/// In a list of files cut short, the Windows installer may be missing: the new version would pass for one that is not for Windows.
#[test]
fn an_answer_cut_short_is_not_read() {
    use std::io::{BufRead, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/SHA256SUMS", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        std::io::BufReader::new(stream.try_clone().unwrap())
            .lines()
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .for_each(drop);
        let start = "HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\n3eaa  Khairan-9.9.9-macos-arm64.dmg\n";
        stream.write_all(start.as_bytes()).unwrap();
    });
    let why = asked_for_real(&url).err().expect("read as a whole").to_string();
    assert!(why.starts_with("GitHub injoignable : curl: ("), "{why}");
}

/// Windows' own curl refuses a site whose certificate does not say where to ask whether it was revoked: that of many
/// companies' networks, which put theirs in place of the site's.
#[test]
fn every_download_has_the_options_that_the_curl_of_the_system_needs() {
    assert_eq!(crate::paths::CURL_OPTIONS.contains(&"--ssl-revoke-best-effort"), cfg!(windows));
    let latest = ask_args("https://api.github.com/repos/made/up");
    let installer = windows::download_args("https://github.com/made/up.exe", Path::new("up.exe"), 10);
    for option in crate::paths::CURL_OPTIONS {
        assert!(latest.contains(option), "{latest:?}");
        assert!(installer.iter().any(|a| a == option), "{installer:?}");
    }
    // One that this computer's does not know would end every download.
    let mut curl = crate::paths::command(crate::paths::resolve_program("curl").unwrap());
    let options = [crate::paths::CURL_OPTIONS, crate::paths::CURL_GIVES_UP].concat();
    assert!(curl.args(options).arg("--version").output().unwrap().status.success());
}

/// What the system's `curl` asks a proxy that answers `answer`, and what the user then reads.
fn through_a_proxy_that_answers(answer: &'static str) -> (String, String) {
    use std::io::{BufRead, Write};
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut curl = crate::paths::command(crate::paths::resolve_program("curl").unwrap());
    curl.args(ask_args("https://api.example/latest")).args(crate::paths::curl_through(Some(proxy.local_addr().unwrap().to_string())));
    // Whoever runs the tests may have set some addresses to go without a proxy.
    curl.env_remove("NO_PROXY").env_remove("no_proxy");
    let (tell, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = proxy.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&stream).read_line(&mut line).unwrap();
        stream.write_all(answer.as_bytes()).unwrap();
        tell.send(line)
    });
    let out = curl.output().unwrap();
    let why = read_answer(out.status.success(), &out.stdout, &out.stderr).err().unwrap().to_string();
    (asked.recv_timeout(Duration::from_secs(10)).unwrap(), why)
}

/// As in a company whose network lets nothing out but by its proxy.
#[test]
fn the_curl_of_the_system_asks_the_proxy_that_it_is_given() {
    let (asked, why) = through_a_proxy_that_answers("HTTP/1.1 502 Bad Gateway\r\n\r\n");
    assert_eq!(asked, "CONNECT api.example:443 HTTP/1.1\r\n");
    // The number of the error is not the same in every version of `curl`.
    assert!(why.starts_with("GitHub injoignable : curl: (") && why.contains("502"), "{why}");
    assert!(crate::paths::curl_through(None).is_empty());
}

#[test]
fn a_proxy_that_asks_who_you_are_is_told_in_plain_words() {
    let (_, why) = through_a_proxy_that_answers(
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"example\"\r\nContent-Length: 0\r\n\r\n",
    );
    assert_eq!(why, "GitHub injoignable : le proxy de votre réseau demande de s'identifier, ce que Khairan ne sait pas faire");
    assert_eq!(
        crate::i18n_messages::localize("en", &why),
        "GitHub unreachable: your network's proxy asks you to sign in, which Khairan cannot do"
    );
    // As an older `curl` says it.
    let old = read_answer(false, b"\n\n000", b"curl: (56) Received HTTP code 407 from proxy after CONNECT\n").err().unwrap();
    assert_eq!(old.to_string(), why);
    // Not a status.
    let slow = "curl: (28) Failed to connect to api.github.com port 443 after 407 ms: Timeout was reached";
    assert!(read_answer(false, b"\n\n000", slow.as_bytes()).err().unwrap().to_string().ends_with(slow));
}

/// A server that goes silent, or a computer that wakes up on another network: an update must not say « Installation… »
/// for ever.
#[test]
fn a_download_of_an_update_gives_up_on_a_connection_that_goes_silent() {
    let installer = windows::download_args("https://github.com/made/up.exe", Path::new("up.exe"), 10);
    let limits = crate::paths::CURL_GIVES_UP;
    assert!(installer.windows(limits.len()).any(|w| w.iter().zip(limits).all(|(a, l)| a == l)), "{installer:?}");
    // What the update of a Mac and of Linux runs: each download of a file goes through `fetch`.
    assert!(INSTALL_SCRIPT.contains(&format!("curl --retry 3 {} \"$@\"", limits.join(" "))), "fetch has the same limits");
    let bare: Vec<&str> = INSTALL_SCRIPT.lines().filter(|l| l.contains("curl -") && l.contains("-o \"$TMP")).collect();
    assert!(bare.is_empty(), "{bare:?}");
}

fn release(tag: &str) -> Release {
    Release {
        tag_name: tag.into(),
        html_url: Some(format!("https://github.com/{REPO}/releases/tag/{tag}")),
        body: Some("Notes".into()),
        published_at: Some("2026-11-30T09:00:00Z".into()),
        draft: false,
        prerelease: false,
        assets: vec![],
    }
}

/// An update installed and waiting for a restart (as `install` leaves it).
fn installed(inner: &Inner, version: &str) -> Option<String> {
    let message = Some(format!("Khairan {version} est installé : redémarrez pour l'utiliser."));
    let mut u = inner.update.lock().unwrap();
    u.latest = Some(version.into());
    u.available = true;
    u.can_install = true;
    u.state = "installed".into();
    u.message = message.clone();
    message
}

#[tokio::test]
async fn check_after_install_keeps_restart_and_installs_nothing() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    let message = installed(&inner, "9.9.9");
    assert!(start_check(&inner));
    assert_eq!(inner.update_status().state, "installed", "\"Restart\" stays offered during the check");
    let st = finish_check(&inner, Ok(Some(release("v9.9.9"))), InstallHere::now()).unwrap();
    assert_eq!(st.state, "installed", "\"Restart\" stays offered after the check");
    assert_eq!(st.message, message);
    assert!(st.available, "the running binary is still the old version");
    assert!(st.checked_at.is_some());
    assert!(!auto_install_due(&st), "the periodic check does not install the same version again");

    // A newer version published before the restart: restarting is still what to do first.
    assert!(start_check(&inner));
    let st = finish_check(&inner, Ok(Some(release("v9.9.10"))), InstallHere::now()).unwrap();
    assert_eq!((st.state.as_str(), st.latest.as_deref()), ("installed", Some("9.9.10")));
    assert!(!auto_install_due(&st));
    core.shutdown();
}

#[tokio::test]
async fn failed_check_after_install_keeps_restart() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    let message = installed(&inner, "9.9.9");
    assert!(start_check(&inner));
    assert!(finish_check(&inner, Err(anyhow::anyhow!("GitHub injoignable")), InstallHere::now()).is_err());
    let st = inner.update_status();
    assert_eq!(st.state, "installed", "a network failure does not hide \"Restart\"");
    assert_eq!(st.message, message);
    // And the next successful check does not fall back to "idle" either.
    assert!(start_check(&inner));
    let st = finish_check(&inner, Ok(Some(release("v9.9.9"))), InstallHere::now()).unwrap();
    assert_eq!(st.state, "installed");
    assert!(!auto_install_due(&st));
    core.shutdown();
}

#[tokio::test]
async fn check_without_install_offers_the_new_version() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    assert!(start_check(&inner));
    assert_eq!(inner.update_status().state, "checking");
    let st = finish_check(&inner, Ok(Some(release("v9.9.9"))), InstallHere::now()).unwrap();
    assert_eq!((st.state.as_str(), st.latest.as_deref(), st.available), ("idle", Some("9.9.9"), true));
    assert_eq!(auto_install_due(&st), st.can_install, "installed automatically when this computer can");
    // An install in progress is left alone.
    inner.update.lock().unwrap().state = "installing".into();
    assert!(!start_check(&inner));
    core.shutdown();
}

// ------------------------------------------------------------------ Windows (issue #971)

/// Once it ran, the installer of an update is of no use: the version that it installed removes it soon after it starts.
/// One that this process downloads, or that waits for it to quit, is kept; so are all of them while another Khairan is the
/// one that runs, since what waits is known to its process alone.
#[tokio::test(start_paused = true)]
async fn the_installer_of_a_past_update_is_removed() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    // Nothing is asked of GitHub.
    let mut settings = core.settings();
    settings.updates.check = false;
    core.save_settings(settings).unwrap();
    let folder = crate::paths::home().join("updates");
    let past = folder.join("9.9.8").join(windows::installer_name("9.9.8"));
    std::fs::create_dir_all(past.parent().unwrap()).unwrap();
    std::fs::write(&past, b"installer").unwrap();

    spawn(inner.clone());
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(past.exists(), "another Khairan runs");
    inner.owns_heartbeat.store(true, Ordering::SeqCst);
    for state in ["installing", "installed"] {
        inner.update.lock().unwrap().state = state.into();
        tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        assert!(past.exists(), "{state}");
    }
    inner.update.lock().unwrap().state = "idle".into();
    tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
    assert!(!folder.exists());
    core.shutdown();
}

/// An update was to be installed when Khairan last closed, and this version still runs: the user reads it, once.
#[tokio::test(start_paused = true)]
async fn an_update_that_did_not_go_through_is_told() {
    for (version, tried, expected) in [("9.9.8", true, true), ("9.9.8", false, false), (CURRENT, true, false), ("0.0.1", true, false)] {
        let what = format!("{version}, tried: {tried}");
        let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let inner = core.inner.clone();
        // Nothing is asked of GitHub.
        let mut settings = core.settings();
        settings.updates.check = false;
        core.save_settings(settings).unwrap();
        inner.owns_heartbeat.store(true, Ordering::SeqCst);
        let folder = crate::paths::home().join("updates").join(version);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(windows::installer_name(version)), b"installer").unwrap();
        if tried {
            std::fs::write(folder.join(windows::TRIED), b"").unwrap();
        }
        let mut events = core.subscribe();
        let mut notified = move || {
            let told = std::iter::from_fn(|| events.try_recv().ok());
            told.filter_map(|e| if let CoreEvent::Notify { title, .. } = e { Some(title) } else { None }).collect::<Vec<_>>()
        };

        spawn(inner.clone());
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(!folder.exists(), "{what}");
        let st = inner.update_status();
        if expected {
            let said = format!("Khairan 9.9.8 n'a pas pu être installé, et la version {CURRENT} est toujours là.");
            assert_eq!(st.state, "error", "{what}");
            assert!(st.message.as_deref().is_some_and(|m| m.starts_with(&said)), "{what}: {:?}", st.message);
            assert_eq!(notified(), ["Khairan 9.9.8 n'a pas pu être installé"], "{what}");
        } else {
            assert_eq!(st.state, "idle", "{what}");
            assert_eq!(notified(), Vec::<String>::new(), "{what}");
        }
        tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        assert_eq!(notified(), Vec::<String>::new(), "{what}: not told again");
        core.shutdown();
    }
}

/// The automatic install leaves the next try of an update that did not go through to the user, until the next check: it would
/// otherwise start again each time Khairan opens. One that the user started meanwhile is left alone.
#[tokio::test]
async fn an_update_that_did_not_go_through_is_not_tried_again_at_once() {
    let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let inner = core.inner.clone();
    let here = || InstallHere { dir: None, blocker: None, fallback: false };
    assert!(start_check(&inner));
    assert!(auto_install_due(&finish_check(&inner, Ok(Some(release("v9.9.9"))), here()).unwrap()));
    tell_not_installed(&inner, "9.9.9");
    let st = inner.update_status();
    assert!(!auto_install_due(&st));
    assert!(st.available && st.can_install, "the user can");
    assert!(start_check(&inner));
    assert!(auto_install_due(&finish_check(&inner, Ok(Some(release("v9.9.9"))), here()).unwrap()));
    for state in ["installing", "installed"] {
        inner.update.lock().unwrap().state = state.into();
        let mut events = core.subscribe();
        tell_not_installed(&inner, "9.9.9");
        assert_eq!(inner.update_status().state, state);
        assert!(!std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, CoreEvent::Notify { .. })), "{state}");
    }
    core.shutdown();
}

/// The Windows first-install script (`scripts/install.ps1`).
const INSTALL_PS1: &str = include_str!("../../../../scripts/install.ps1");

#[test]
fn windows_install_script_carries_the_release_keys_and_names_the_release_asset() {
    let keys: Vec<&str> = RELEASE_SIGNERS.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    let value = INSTALL_PS1.split("\n$ReleaseSigners = '").nth(1).and_then(|r| r.split('\'').next()).expect("no $ReleaseSigners");
    assert_eq!(value.lines().collect::<Vec<_>>(), keys, "update $ReleaseSigners in scripts/install.ps1");
    assert!(INSTALL_PS1.contains("\"Khairan-$Value-windows-x64-setup.exe\""), "install.ps1 and the core name the installer alike");
    assert_eq!(windows::installer_name("1.2.3"), "Khairan-1.2.3-windows-x64-setup.exe");
    // Windows PowerShell 5.1 reads a script without a byte order mark in the system code page.
    assert!(INSTALL_PS1.is_ascii(), "install.ps1 must stay ASCII");
    assert!(INSTALL_PS1.contains("$Value -match '^[0-9]+\\.[0-9]+\\.[0-9]+$'"), "install.ps1 accepts X.Y.Z only");
    for needle in ["-Y verify", "-n $Namespace", "$Namespace = 'steno-release'", "SHA256SUMS.sig", "does not match the signed SHA256SUMS"] {
        assert!(INSTALL_PS1.contains(needle), "install.ps1 no longer contains {needle}");
    }
}

#[test]
fn windows_installer_is_per_user_unsigned_and_bootstraps_webview2() {
    // D-005: no Authenticode signing for now; the hash and SHA256SUMS.sig checks protect it.
    let text = include_str!("../../../../app/src-tauri/tauri.windows.conf.json");
    let conf: serde_json::Value = serde_json::from_str(text).unwrap();
    let bundle = &conf["bundle"];
    assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
    let windows = &bundle["windows"];
    assert_eq!(windows["nsis"]["installMode"], "currentUser", "per user, no administrator prompt");
    assert_eq!(windows["webviewInstallMode"]["type"], "downloadBootstrapper");
    assert_eq!(windows["allowDowngrades"], false, "an older installer never replaces a newer version silently");
    assert!(!text.contains("signCommand") && !text.contains("certificateThumbprint"), "D-005: unsigned preview");
    // The sidecars are bundled as `binaries/<name>-<triple>.exe`, from the main configuration.
    assert!(bundle.get("externalBin").is_none(), "the sidecars come from tauri.conf.json");
    // The programs never go to the data folder (%LOCALAPPDATA%\Steno, `paths::home`): an
    // uninstall or a failed update must not work there.
    assert_eq!(windows["nsis"]["installerHooks"], "windows/installer-hooks.nsh");
    let hooks = include_str!("../../../../app/src-tauri/windows/installer-hooks.nsh");
    assert!(hooks.is_ascii());
    assert!(hooks.contains("!macro NSIS_HOOK_PREINSTALL\n  ${If} $INSTDIR == \"$LOCALAPPDATA\\${PRODUCTNAME}\"\n"), "{hooks}");
    assert!(hooks.contains("StrCpy $INSTDIR \"$LOCALAPPDATA\\Programs\\${PRODUCTNAME}\"\n    SetOutPath $INSTDIR\n"), "{hooks}");
    let product: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(product["productName"], "Khairan", "PRODUCTNAME names the data folder the hook keeps the programs out of");
    let release = include_str!("../../../../.github/workflows/release.yml");
    let smoke = workflow_job(release, "windows");
    assert!(smoke.contains("DIR=\"$LOCAL/Programs/Khairan\"") && smoke.contains("the silent uninstall touched the data folder"), "{smoke}");
}

#[test]
fn the_windows_installer_waits_for_the_webview2_that_windows_installs_by_itself() {
    // A new Windows 10 installs WebView2 in its first minutes. Asked for it at the same moment, Microsoft's installer fails, and
    // Tauri's section stops everything there, when WebView2 is about to come. A section of ours comes before it: it asks first,
    // waits, and never stops anything.
    let hooks = include_str!("../../../../app/src-tauri/windows/installer-hooks.nsh");
    let before = hooks.split("!macro NSIS_HOOK_PREFINISHPAGE\n").nth(1).and_then(|r| r.split("!macroend").next()).unwrap();
    let section =
        before.split("\n  Section\n").nth(1).and_then(|r| r.split("\n  SectionEnd\n").next()).expect("a section declared before Tauri's");
    let at = |line: &str| section.find(line).unwrap_or_else(|| panic!("« {line} » is missing: {section}"));
    assert!(at("ExecWait ") < at("Sleep "), "{section}");
    for stops in ["Abort", "Quit", "MessageBox", "SetErrorLevel"] {
        assert!(!section.contains(stops), "{stops}: {section}");
    }
    // An update leaves WebView2 alone, as Tauri's section does.
    assert!(at("$UpdateMode <> 1\n") < at("NSISdl::download "), "{section}");
}

#[test]
fn the_windows_installer_replaces_and_removes_its_programs_even_when_they_run() {
    // Windows writes over no program that runs and deletes none: `khairan mcp`, which an agent keeps open, would stay in its
    // old version. The hooks name every program the installer carries.
    let hooks = include_str!("../../../../app/src-tauri/windows/installer-hooks.nsh");
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    let helpers = conf["bundle"]["externalBin"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().rsplit('/').next().unwrap());
    let programs: Vec<&str> = ["khairan-app", "khairan"].into_iter().chain(helpers).collect();
    assert_eq!(programs.len(), 4, "{programs:?}");
    let part = |name: &str| hooks.split(&format!("!macro {name}\n")).nth(1).and_then(|r| r.split("!macroend").next()).unwrap_or_default();
    let (install, uninstall) = (part("NSIS_HOOK_PREINSTALL"), part("NSIS_HOOK_PREUNINSTALL"));
    for program in programs {
        assert!(install.contains(&format!("!insertmacro KHAIRAN_PUT_ASIDE \"{program}.exe\"\n")), "{program}: {install}");
        assert!(uninstall.contains(&format!("!insertmacro KHAIRAN_REMOVE \"{program}.exe\"\n")), "{program}: {uninstall}");
    }
    // The app is closed first: someone who says no keeps an app whose programs are all in place. Not by Tauri's check, which
    // gives up when something else has the app's file open, such as an antivirus.
    for (part, next) in [(install, "KHAIRAN_PUT_ASIDE"), (uninstall, "KHAIRAN_REMOVE")] {
        let closed = part.find("!insertmacro KHAIRAN_CLOSE_APP\n").expect("the app is closed first");
        assert!(closed < part.find(next).unwrap(), "{part}");
        assert!(!part.contains("!insertmacro CheckIfAppIsRunning"), "{part}");
    }
}

#[test]
fn the_windows_installer_asks_for_room_before_it_touches_anything() {
    // Everything is unpacked in the temporary folder before the first program is written, and the old programs are gone by
    // then: on a disk that filled up, an update left no Khairan at all. The CI installs on such a disk (`windows-installer`).
    let hooks = include_str!("../../../../app/src-tauri/windows/installer-hooks.nsh");
    let install = hooks.split("!macro NSIS_HOOK_PREINSTALL\n").nth(1).and_then(|r| r.split("!macroend").next()).unwrap();
    let at = |line: &str| install.find(line).unwrap_or_else(|| panic!("« {line} » is missing: {install}"));
    // Where it unpacks, and where the programs go, which its folder decides.
    for folder in ["$TEMP", "$INSTDIR"] {
        let asked = at(&format!("!insertmacro KHAIRAN_NEEDS_ROOM \"{folder}\"\n"));
        assert!(at("StrCpy $INSTDIR ") < asked && asked < at("!insertmacro KHAIRAN_CLOSE_APP\n"), "{folder}: {install}");
    }
    // The installation command says it in words.
    assert!(hooks.contains("SetErrorLevel 3\n"), "{hooks}");
    let script = include_str!("../../../../scripts/install.ps1");
    assert!(script.contains("if ($code -eq 3) { Stop-Install \"not enough free space"), "{script}");
}

#[test]
fn the_windows_installer_of_a_newer_version_takes_the_place_of_the_old_one() {
    let hooks = include_str!("../../../../app/src-tauri/windows/installer-hooks.nsh");
    let part = |name: &str| hooks.split(&format!("!macro {name}\n")).nth(1).and_then(|r| r.split("!macroend").next()).unwrap_or_default();
    let at = |part: &str, line: &str| part.find(line).unwrap_or_else(|| panic!("« {line} » is missing: {part}"));
    // With its window: after the welcome, Tauri's pages would advise to uninstall the old version, which ends an agent's
    // `khairan mcp`, then ask for a folder, where a second Khairan would go. For a newer version, they are skipped.
    let leave = hooks
        .split("!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ")
        .nth(1)
        .and_then(|r| r.lines().next())
        .expect("something runs when the welcome ends");
    let welcome = part("NSIS_HOOK_PREFINISHPAGE");
    assert!(at(welcome, &format!("Function {leave}\n")) < at(welcome, "${If} $0 = 1\n"));
    assert!(at(welcome, "${If} $0 = 1\n") < at(welcome, "StrCpy $PassiveMode 1\n"));
    // Someone is there again to say whether the app may be closed, and to see the last page.
    let install = part("NSIS_HOOK_PREINSTALL");
    assert!(at(install, "StrCpy $PassiveMode 0\n") < at(install, "!insertmacro KHAIRAN_CLOSE_APP\n"));
    // Without a window: an icon thrown away does not come back, and the uninstaller asks for no language.
    let silent = install.split("  ${If} ${Silent}\n").nth(1).and_then(|r| r.split("\n  ${EndIf}\n").next()).unwrap_or_default();
    at(silent, "\"${MUI_LANGDLL_REGISTRY_VALUENAME}\" $LANGUAGE\n");
    assert!(at(silent, "${FileExists} \"$INSTDIR\\${MAINBINARYNAME}.exe\"\n") < at(silent, "StrCpy $UpdateMode 1\n"));
}

#[test]
fn the_windows_installer_shows_khairan_and_not_the_pictures_of_nsis() {
    // The icon is that of the file in the browser and the Explorer too, where nothing else says whose program it is.
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.windows.conf.json")).unwrap();
    let nsis = &conf["bundle"]["windows"]["nsis"];
    let app: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    assert!(app["bundle"]["icon"].as_array().unwrap().contains(&nsis["installerIcon"]), "the app's own icon: {nsis}");
    assert_eq!(nsis["uninstallerIcon"], nsis["installerIcon"]);
    // NSIS stretches the picture to its place, 164 x 314 on a screen at 100 %, and leaves the place empty, without a word,
    // when it cannot read the file: it wants plain pixels, 24 bits each, as every version of Windows does.
    let side = nsis["sidebarImage"].as_str().expect("a picture beside the first and the last page");
    let bmp = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri").join(side)).unwrap();
    let number = |at: usize| u32::from_le_bytes(bmp[at..at + 4].try_into().unwrap());
    assert_eq!(&bmp[..2], b"BM", "{side}");
    assert_eq!((number(14), bmp[28], number(30)), (40, 24, 0), "{side}: a plain header, 24 bits, not compressed");
    let (width, height) = (number(18), number(22));
    assert_eq!(width * 314, height * 164, "{side}: {width} x {height} would be drawn out of shape");
}

/// A PowerShell that runs `scripts/install.ps1` and, on Windows, the code page of its console.
#[derive(Clone, Copy, Debug)]
struct PowerShell {
    program: &'static str,
    page: &'static str,
}

/// Those of this machine. On Windows, first the one of the documented command (Windows PowerShell 5.1, `powershell`): in
/// the console of a computer in French, then in one set to UTF-8 (65001), as GitHub's machines have and as Windows
/// offers. Elsewhere, PowerShell 7 (`pwsh`) or none.
fn powershells() -> Vec<PowerShell> {
    let shell = |program, page| PowerShell { program, page };
    let all = if cfg!(windows) {
        vec![shell("powershell", "850"), shell("powershell", "65001"), shell("pwsh", "65001")]
    } else {
        vec![shell("pwsh", "")]
    };
    let found: Vec<PowerShell> = all.into_iter().filter(|s| crate::paths::resolve_program(s.program).is_ok()).collect();
    assert!(!cfg!(windows) || found.iter().any(|s| s.program == "powershell"), "Windows PowerShell is missing");
    if found.is_empty() {
        tracing::warn!("skipped: no PowerShell (pwsh) on this machine");
    }
    found
}

/// Runs `body` in `work`, after the functions of `scripts/install.ps1` (dot-sourced). Returns its success and its output.
fn run_with_install_ps1(shell: PowerShell, work: &Path, body: &str, env: &[(&str, &str)]) -> (bool, String) {
    std::fs::write(work.join("install.ps1"), INSTALL_PS1).unwrap();
    std::fs::write(work.join("body.ps1"), format!(". (Join-Path $PSScriptRoot 'install.ps1')\n{body}\n")).unwrap();
    // On Windows, `paths::command` gives it a console of its own: `chcp` changes no other one.
    let mut command = crate::paths::command(if cfg!(windows) { "cmd" } else { shell.program });
    if cfg!(windows) {
        command.args(["/d", "/c", "chcp", shell.page, ">nul", "&", shell.program]);
    }
    let out = command
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", "body.ps1"])
        .envs(env.iter().copied())
        .current_dir(work)
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Runs `Assert-Release` of `scripts/install.ps1` on the release folder `work`, trying the ssh-keygen programs
/// `candidates`. Returns its success and its output.
fn run_install_ps1(shell: PowerShell, work: &Path, signers: &str, file: &str, candidates: &[PathBuf]) -> (bool, String) {
    let list: Vec<String> = candidates.iter().map(|c| c.display().to_string()).collect();
    let body = r#"try {
    $exe = Assert-Release @($env:T_CANDIDATES -split '\|' | Where-Object { $_ }) $env:T_SIGNERS $PSScriptRoot $env:T_FILE
    Write-Output "verified with $exe"
} catch {
    Write-Output $_.Exception.Message
    exit 3
}"#;
    run_with_install_ps1(shell, work, body, &[("T_CANDIDATES", &list.join("|")), ("T_SIGNERS", signers), ("T_FILE", file)])
}

/// The installer of the release that the tests of `scripts/install.ps1` make.
const TEST_INSTALLER: &str = "Khairan-9.9.9-windows-x64-setup.exe";

/// The key lines of a script that trusts `key` only.
fn trusting(key: &TestKey) -> String {
    format!("# throwaway test key\nrelease@test namespaces=\"git,steno-release\" {}", key.public())
}

/// A release folder: `installer`, `SHA256SUMS` that lists it as `listed`, signed by `by`.
fn signed_release(installer: &[u8], listed: &str, by: &TestKey) -> tempfile::TempDir {
    use sha2::Digest;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(TEST_INSTALLER), installer).unwrap();
    let hash: String = sha2::Sha256::digest(installer).iter().map(|b| format!("{b:02x}")).collect();
    let sums = format!("{}  khairan_9.9.9_amd64.deb\n{hash}  {listed}\n", "0".repeat(64));
    std::fs::write(d.path().join("SHA256SUMS"), &sums).unwrap();
    std::fs::write(d.path().join("SHA256SUMS.sig"), by.sign("steno-release", sums.as_bytes())).unwrap();
    d
}

/// A fake `ssh-keygen` that prints `output` and exits with `code`, whatever it is asked.
fn fake_ssh_keygen(dir: &Path, name: &str, output: &str, code: u8) -> PathBuf {
    if cfg!(windows) {
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(&path, format!("@echo off\r\necho {output}\r\nexit /b {code}\r\n")).unwrap();
        path
    } else {
        let path = dir.join(name);
        #[cfg(unix)]
        crate::test_programs::write(&path, &format!("#!/bin/sh\necho '{output}'\nexit {code}\n"));
        path
    }
}

#[test]
fn windows_install_script_accepts_the_release_whatever_its_console_writes_in() {
    let ssh_keygen = crate::paths::resolve_program("ssh-keygen").expect("this test needs ssh-keygen (OpenSSH)");
    let key = TestKey::new(7);
    let release = signed_release(b"installer", TEST_INSTALLER, &key);
    for shell in powershells() {
        let (ok, out) = run_install_ps1(shell, release.path(), &trusting(&key), TEST_INSTALLER, std::slice::from_ref(&ssh_keygen));
        assert!(ok && out.contains("verified with"), "{shell:?}: {out}");
    }
}

#[test]
fn windows_install_script_takes_the_package_where_it_runs() {
    let Some(&shell) = powershells().first() else { return };
    let work = tempfile::tempdir().unwrap();
    // Windows 11 runs x64 programs on an ARM processor, Windows 10 (build 19045) does not.
    let body = "foreach ($pc in 'AMD64 19045', 'AMD64 26200', 'ARM64 26200', 'ARM64 19045', 'x86 19045') { $processor, $build = $pc -split ' '; \"$pc $(Test-RunsPackage $processor $build)\" }";
    let (ok, out) = run_with_install_ps1(shell, work.path(), body, &[]);
    assert!(ok, "{out}");
    let said: Vec<&str> = out.lines().map(str::trim).collect();
    assert_eq!(said, ["AMD64 19045 True", "AMD64 26200 True", "ARM64 26200 True", "ARM64 19045 False", "x86 19045 False"]);
}

/// A site that answers as github.com does: the latest release of `repo` leads to the page of `v9.9.9`, that of any other
/// repository to a list of releases, which is empty.
fn site_of_releases(repo: &str) -> String {
    use std::io::{BufRead, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let (here, releases) = (site.clone(), format!("/{repo}/releases"));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            let asked = lines.next().unwrap_or_default();
            let of_the_api = lines.take_while(|line| !line.is_empty()).any(|line| line.contains("application/vnd.github"));
            let path = asked.split(' ').nth(1).unwrap_or_default();
            let leads_to = path.strip_suffix("/latest").map(|of| {
                let tag = if of == releases { "/tag/v9.9.9" } else { "" };
                format!("Location: {here}{of}{tag}\r\n")
            });
            // Asked as the API is, GitHub's page of the releases refuses.
            let status = if leads_to.is_some() { "302 Found" } else { ["200 OK", "406 Not Acceptable"][usize::from(of_the_api)] };
            let answer = format!("HTTP/1.1 {status}\r\n{}Content-Length: 0\r\nConnection: close\r\n\r\n", leads_to.unwrap_or_default());
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    site
}

/// GitHub's API gives the latest version to sixty requests an hour from one address, and a whole company has one: the
/// others read « (403) Forbidden » and nothing was installed. The page of the latest release has no such limit.
#[test]
fn windows_install_script_finds_the_latest_release_without_the_api_of_github() {
    let work = tempfile::tempdir().unwrap();
    let body = "try { \"latest: $(Get-LatestVersion $env:T_SITE)\" } catch { $_.Exception.Message }";
    for shell in powershells() {
        for (site, said) in [
            (site_of_releases(REPO), "latest: 9.9.9"),
            (site_of_releases("another/one"), "Error: could not find the latest release of khairan-app/khairan."),
        ] {
            let (ok, out) = run_with_install_ps1(shell, work.path(), body, &[("T_SITE", &site)]);
            assert!(ok, "{shell:?}: {out}");
            assert_eq!(out.trim(), said, "{shell:?}");
        }
    }
    assert!(!INSTALL_PS1.contains("api.github.com"));
}

/// The same on macOS and Linux, where the repository of before the move is asked next.
#[cfg(unix)]
#[test]
fn install_script_finds_the_latest_release_without_the_api_of_github() {
    let work = tempfile::tempdir().unwrap();
    // On any system, up to the download: the site has no package.
    let bin = fake_tools(work.path(), &["apt-get", "getconf", "ldd"]);
    crate::test_programs::write(&bin.join("uname"), "#!/bin/sh\n[ \"$1\" = -m ] && echo x86_64 || echo Linux\n");
    let curl = crate::paths::resolve_program("curl").unwrap();
    let ours = r#"#!/bin/sh
for a in "$@"; do
  shift
  case "$a" in *releases/download*) exit 22 ;; esac
  set -- "$@" "$(printf '%s' "$a" | sed "s|https://github.com|$T_SITE|")"
done
exec "$T_CURL" "$@"
"#;
    crate::test_programs::write(&bin.join("curl"), ours);
    std::fs::write(work.path().join("install.sh"), INSTALL_SCRIPT).unwrap();
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    for (site, said) in [
        (site_of_releases(REPO), "Downloading Khairan 9.9.9…"),
        (site_of_releases(&install_script_value("LEGACY_REPO")), "Downloading Khairan 9.9.9…"),
        (site_of_releases("another/one"), "Error: could not find the latest release of khairan-app/khairan."),
        // Out of reach: why, in curl's words.
        (format!("http://{nobody}"), "curl: (7)"),
    ] {
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let mut sh = crate::paths::command("sh");
        let out =
            sh.arg("install.sh").current_dir(work.path()).env("PATH", path).env("T_SITE", &site).env("T_CURL", &curl).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(text.contains(said) && !out.status.success(), "{text}");
    }
    assert!(!INSTALL_SCRIPT.contains("api.github.com"));
}

/// The installer gives back the app that was opened while it worked: a script that also waited for what the installer starts
/// would end with the app, hours later.
#[cfg(windows)]
#[test]
fn windows_install_script_waits_for_the_installer_alone() {
    let work = tempfile::tempdir().unwrap();
    // Starts a program that stays for a minute, in a folder that is not to be deleted, then ends.
    std::fs::write(work.path().join("setup.cmd"), "@start \"\" /b /d \"%SystemRoot%\" ping -n 60 127.0.0.1\r\n@exit 3\r\n").unwrap();
    for shell in powershells() {
        let since = std::time::Instant::now();
        let (ok, out) = run_with_install_ps1(shell, work.path(), "\"exit $(Invoke-Installer (Join-Path $PSScriptRoot 'setup.cmd'))\"", &[]);
        assert!(ok && out.contains("exit 3"), "{shell:?}: {out}");
        assert!(since.elapsed() < Duration::from_secs(45), "{shell:?}: {:?}", since.elapsed());
    }
}

#[test]
fn windows_install_script_verifies_before_installing() {
    // Runs wherever PowerShell is (the Windows and Ubuntu runners have it).
    let Some(&shell) = powershells().first() else { return };
    let ssh_keygen = crate::paths::resolve_program("ssh-keygen").expect("this test needs ssh-keygen (OpenSSH)");
    let (key, stranger) = (TestKey::new(7), TestKey::new(8));
    let (signers, file, release) = (trusting(&key), TEST_INSTALLER, signed_release);
    let check = |d: &tempfile::TempDir, candidates: &[PathBuf], ok: bool, why: &str| {
        let (success, out) = run_install_ps1(shell, d.path(), &signers, file, candidates);
        assert_eq!(success, ok, "{out}");
        assert!(out.contains(why), "expected \"{why}\":\n{out}");
    };
    let real = std::slice::from_ref(&ssh_keygen);

    let good = release(b"installer", file, &key);
    check(&good, real, true, "verified with");
    // Installer replaced after signing.
    std::fs::write(good.path().join(file), b"something else").unwrap();
    check(&good, real, false, "does not match the signed SHA256SUMS");
    // Signed by a key the script does not carry.
    check(&release(b"installer", file, &stranger), real, false, "SHA256SUMS is not signed by the release key");
    // Not listed (another version's installer).
    check(&release(b"installer", "Khairan-9.9.8-windows-x64-setup.exe", &key), real, false, "is not listed once");
    // No ssh-keygen: refused, saying how to get one.
    check(&release(b"installer", file, &key), &[], false, "OpenSSH Client");
    // A tool that accepts anything is never trusted; one too old to verify is reported.
    let tools = tempfile::tempdir().unwrap();
    let yes = fake_ssh_keygen(tools.path(), "always-yes", "Good signature", 0);
    check(&release(b"installer", file, &key), &[yes], false, "cannot be trusted");
    let old = fake_ssh_keygen(tools.path(), "too-old", "unknown option -- Y", 1);
    check(&release(b"installer", file, &key), std::slice::from_ref(&old), false, "OpenSSH 8.1 or later");
    // The first tool that verifies for real is used.
    check(&release(b"installer", file, &key), &[old, ssh_keygen], true, "verified with");
}

/// A draft of v9.9.9 for scripts/sign-release.sh with Apple signing: a throwaway repository (its
/// own release key, the signed tag), a real macOS archive, and fakes. `gh` keeps the draft in
/// `draft/` (`.published` once published), verifies an attestation for a copy of a file of
/// `attested/` (logged to `calls.log`), and serves the Release workflow's macOS artifact from
/// `artifact/` when `FAKE_RUN` names a run. The Apple tools log their calls to `calls.log`, `uname`
/// says Darwin and `security` lists the identities written to `identities`. The repository also
/// holds what `--local` packages (Cargo.toml, notices, entitlements), and `make app cli` writes a
/// fake build of the app and the CLI to `target/release/`.
#[cfg(unix)]
struct AppleSigning {
    dir: tempfile::TempDir,
}

#[cfg(unix)]
impl AppleSigning {
    const TAR: &'static str = "Khairan-9.9.9-macos-arm64.tar.gz";
    const DEB: &'static str = "khairan_9.9.9_amd64.deb";

    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let h = AppleSigning { dir: tempfile::tempdir().unwrap() };
        let (src, bin, pkg_src) = (h.path("src"), h.path("bin"), h.path("pkg-src"));
        for dir in [&src.join("scripts"), &src.join("crates/khairan-core"), &bin, &pkg_src.join("Khairan.app/Contents/MacOS")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        for dir in ["uploaded", "draft", "attested", "artifact"] {
            std::fs::create_dir_all(h.path(dir)).unwrap();
        }
        // A real synthetic macOS .tar.gz with Khairan.app, helper binaries, khairan CLI, entitlements and notices.
        std::fs::write(pkg_src.join("Khairan.app/Contents/MacOS/khairan-app"), b"main").unwrap();
        std::fs::write(pkg_src.join("Khairan.app/Contents/MacOS/khairan-audio"), b"audio").unwrap();
        std::fs::write(pkg_src.join("Khairan.app/Contents/MacOS/khairan-llm"), b"llm").unwrap();
        std::fs::write(pkg_src.join("khairan"), b"cli").unwrap();
        std::fs::write(pkg_src.join("local-signing.sh"), b"#!/bin/sh\necho -\n").unwrap();
        std::fs::write(pkg_src.join("Khairan.entitlements"), b"<plist/>").unwrap();
        std::fs::write(pkg_src.join("LICENSE"), b"MIT").unwrap();
        std::fs::write(pkg_src.join("NOTICE.md"), b"Notice").unwrap();
        let tar = h.path("draft").join(Self::TAR);
        let tar_ok = Command::new("tar")
            .args(["-C"])
            .arg(&pkg_src)
            .args(["-czf"])
            .arg(&tar)
            .args(["Khairan.app", "khairan", "local-signing.sh", "Khairan.entitlements", "LICENSE", "NOTICE.md"])
            .status()
            .unwrap();
        assert!(tar_ok.success());
        std::fs::write(h.path("draft").join(Self::DEB), b"deb").unwrap();
        for f in [Self::TAR, Self::DEB] {
            std::fs::write(h.path("draft").join(format!("{f}.sigstore.json")), b"bundle").unwrap();
            std::fs::copy(h.path("draft").join(f), h.path("attested").join(f)).unwrap();
        }
        std::fs::copy(&tar, h.path("artifact").join(Self::TAR)).unwrap();
        std::fs::write(h.path("identities"), "     0 valid identities found\n").unwrap();

        let key = h.path("key");
        assert!(Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&key).status().unwrap().success());
        let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
        let release = format!("publication@test namespaces=\"git,steno-release\" {}", public.trim());
        let installer: String = INSTALL_SCRIPT
            .lines()
            .map(|l| if l.starts_with("RELEASE_SIGNERS=") { format!("RELEASE_SIGNERS='{release}'\n") } else { format!("{l}\n") })
            .collect();
        std::fs::write(src.join("scripts/install.sh"), &installer).unwrap();
        std::fs::write(src.join("scripts/sign-release.sh"), include_str!("../../../../scripts/sign-release.sh")).unwrap();
        std::fs::write(src.join("crates/khairan-core/release-signers"), format!("{release}\n")).unwrap();
        // What --local packages from the working tree.
        std::fs::create_dir_all(src.join("app/src-tauri/macos")).unwrap();
        std::fs::write(src.join("Cargo.toml"), "[workspace.package]\nversion = \"9.9.9\"\n").unwrap();
        std::fs::write(src.join("LICENSE"), b"MIT").unwrap();
        std::fs::write(src.join("NOTICE.md"), b"Notice").unwrap();
        std::fs::write(src.join("scripts/local-signing.sh"), b"#!/bin/sh\necho -\n").unwrap();
        std::fs::write(src.join("app/src-tauri/macos/Khairan.entitlements"), b"<plist/>").unwrap();
        std::fs::write(src.join(".gitignore"), "/target/\n/dist/\n").unwrap();
        std::fs::create_dir_all(src.join("packaging/macos/dmg")).unwrap();
        std::fs::write(src.join("packaging/macos/dmg/background.tiff"), b"picture").unwrap();
        std::fs::write(src.join("packaging/macos/dmg/DS_Store"), b"window of the tag").unwrap();
        let key_cfg = format!("user.signingkey={}", key.display());
        let g = |args: &[&str]| {
            let identity = ["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];
            let signing = ["-c", "gpg.format=ssh", "-c", "gpg.ssh.program=ssh-keygen", "-c", &key_cfg];
            let o = test_git(&src).args(identity).args(signing).args(args).output().unwrap();
            assert!(o.status.success(), "{args:?} : {}", String::from_utf8_lossy(&o.stderr));
        };
        g(&["init", "-q", "-b", "main"]);
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "9.9.9"]);
        g(&["tag", "-s", "v9.9.9", "-m", "9.9.9"]);

        let write_shim = |name: &str, body: &str| {
            let p = bin.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        write_shim(
            "gh",
            r#"echo "gh $*" >> "$FAKE_LOG"
case "$1 $2" in
  "auth status") ;;
  "attestation verify")
    file=$3; bundle=""
    while [ $# -gt 0 ]; do if [ "$1" = --bundle ]; then bundle=$2; fi; shift; done
    echo "gh attestation verify $(basename "$file") bundle=${bundle:+yes}" >> "$FAKE_LOG"
    if [ -n "$bundle" ] && [ ! -f "$bundle" ]; then exit 1; fi
    for a in "$FAKE_ATTESTED"/*; do if cmp -s "$a" "$file"; then exit 0; fi; done
    echo "no attestation for $(basename "$file")" >&2; exit 1 ;;
  "release view")
    case "$*" in
      *isDraft*) if [ -f "$FAKE_DRAFT/.published" ]; then echo false; else echo true; fi ;;
      *) ls "$FAKE_DRAFT" ;;
    esac ;;
  "release download")
    while [ $# -gt 0 ]; do case "$1" in -D) dir=$2; shift ;; -p) cp "$FAKE_DRAFT/$2" "$dir/$2" || exit 1; shift ;; esac; shift; done ;;
  "release upload") for a in "$@"; do if [ -f "$a" ]; then cp "$a" "$FAKE_UPLOADED/"; cp "$a" "$FAKE_DRAFT/"; fi; done ;;
  "release delete-asset") rm -f "$FAKE_DRAFT/$4" ;;
  "release edit") if [ "${FAKE_PUBLISH_FAILS:-0}" = 1 ]; then echo "publishing failed" >&2; exit 1; fi; touch "$FAKE_DRAFT/.published" ;;
  "run list") if [ -n "${FAKE_RUN:-}" ]; then echo "$FAKE_RUN"; fi ;;
  "run download")
    dir=""; while [ $# -gt 0 ]; do if [ "$1" = -D ]; then dir=$2; fi; shift; done
    mkdir -p "$dir" && cp "$FAKE_ARTIFACT"/* "$dir/" ;;
  *) echo "unexpected: gh $*" >&2; exit 1 ;;
esac"#,
        );
        write_shim("codesign", r#"echo "codesign $*" >> "$FAKE_LOG""#);
        write_shim("xcrun", r#"echo "xcrun $*" >> "$FAKE_LOG""#);
        write_shim("spctl", r#"echo "spctl $*" >> "$FAKE_LOG""#);
        write_shim("uname", "echo Darwin");
        // `make app cli`: the release build of the app (sidecar and local AI helper, no CLI inside)
        // and of the CLI, each program answering --version.
        write_shim(
            "make",
            r#"echo "make $*" >> "$FAKE_LOG"
app=target/release/bundle/macos/Khairan.app/Contents
mkdir -p "$app/MacOS" "$app/Resources"
for b in khairan-app khairan-audio khairan-llm; do printf '#!/bin/sh\necho "%s 9.9.9"\n' "$b" > "$app/MacOS/$b"; chmod 755 "$app/MacOS/$b"; done
printf '#!/bin/sh\necho "khairan 9.9.9"\n' > target/release/khairan; chmod 755 target/release/khairan"#,
        );
        write_shim("security", r#"cat "$FAKE_IDENTITIES""#);
        write_shim("ditto", r#"echo "ditto $*" >> "$FAKE_LOG"; last=""; for a in "$@"; do last="$a"; done; echo zip > "$last""#);
        // Also lists what goes into the .dmg (`-srcfolder`).
        write_shim(
            "hdiutil",
            r#"echo "hdiutil $*" >> "$FAKE_LOG"; last=""; src=""
for a in "$@"; do [ "$last" = -srcfolder ] && src="$a"; last="$a"; done
[ -n "$src" ] && (cd "$src" && find . | sed 's/^/dmg: /' | sort >> "$FAKE_LOG" && echo "dmg window: $(cat .DS_Store)" >> "$FAKE_LOG")
echo dmg > "$last""#,
        );
        h
    }

    fn path(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }

    /// A new clone of the repository, as the maintainer's.
    fn clone(&self, name: &str) -> PathBuf {
        let clone = self.path(name);
        assert!(test_git(self.dir.path()).args(["clone", "-q"]).arg(self.path("src")).arg(&clone).status().unwrap().success());
        clone
    }

    /// Runs the clone's sign-release.sh for v9.9.9 (`--yes`) with `args`; returns its success and output.
    fn run(&self, clone: &Path, args: &[&str], env: &[(&str, &str)]) -> (bool, String) {
        let out = Command::new("sh")
            .arg(clone.join("scripts/sign-release.sh"))
            .args(["9.9.9", "--yes", "--notary-profile", "test-prof", "--key"])
            .arg(self.path("key"))
            .args(args)
            .env("PATH", format!("{}:{}", self.path("bin").display(), std::env::var("PATH").unwrap()))
            .env("FAKE_DRAFT", self.path("draft"))
            .env("FAKE_UPLOADED", self.path("uploaded"))
            .env("FAKE_ATTESTED", self.path("attested"))
            .env("FAKE_ARTIFACT", self.path("artifact"))
            .env("FAKE_IDENTITIES", self.path("identities"))
            .env("FAKE_LOG", self.path("calls.log"))
            .envs(env.iter().copied())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("KHAIRAN_RELEASE_KEY")
            .env_remove("STENO_RELEASE_KEY")
            .env_remove("KHAIRAN_APPLE_SIGNING_IDENTITY")
            .output()
            .unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    /// Runs the clone's `sign-release.sh --local` with `args`, from this harness's folder; returns
    /// its success and output.
    fn run_local(&self, clone: &Path, args: &[&str]) -> (bool, String) {
        let out = Command::new("sh")
            .arg(clone.join("scripts/sign-release.sh"))
            .args(["--local", "--notary-profile", "test-prof"])
            .args(args)
            .current_dir(self.dir.path())
            .env("PATH", format!("{}:{}", self.path("bin").display(), std::env::var("PATH").unwrap()))
            .env("FAKE_IDENTITIES", self.path("identities"))
            .env("FAKE_LOG", self.path("calls.log"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("KHAIRAN_APPLE_SIGNING_IDENTITY")
            .output()
            .unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    /// `git rev-parse --short HEAD` of `clone`.
    fn short_commit(clone: &Path) -> String {
        let out = test_git(clone).args(["rev-parse", "--short", "HEAD"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.path("calls.log")).unwrap_or_default()
    }

    fn published(&self) -> bool {
        self.path("draft/.published").exists()
    }
}

/// What the .dmg shows when it is opened, hidden files included.
#[cfg(unix)]
fn top_of_the_dmg(calls: &str) -> Vec<&str> {
    let mut names: Vec<&str> = calls.lines().filter_map(|l| l.strip_prefix("dmg: ./")).filter(|p| !p.contains('/')).collect();
    names.sort_unstable();
    names
}

/// The window of the .dmg (`scripts/dmg-window.py`): the Finder finds its picture by the volume's name and the
/// file's, and places the icons by theirs. Another name in `sign-release.sh`, and the window is a plain one.
#[test]
fn the_dmg_has_the_names_its_window_expects() {
    let window: &[u8] = include_bytes!("../../../../packaging/macos/dmg/DS_Store");
    let sign = include_str!("../../../../scripts/sign-release.sh");
    let holds = |bytes: &[u8]| window.windows(bytes.len()).any(|w| w == bytes);
    let utf16 = |name: &str| name.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    assert!(window.starts_with(b"\0\0\0\x01Bud1"), "not a .DS_Store");
    assert!(sign.contains("hdiutil create -volname Khairan -srcfolder ") && holds(b"/Volumes/Khairan"));
    assert!(sign.contains("/dmg-stage/.background.tiff\"") && holds(b"Khairan:.background.tiff"));
    assert!(sign.contains("/dmg-stage/.DS_Store\""));
    for icon in ["Khairan.app", "Applications"] {
        assert!(holds(&utf16(icon)), "{icon}");
    }
    assert!(!holds(b"pBBk"), "with this record, macOS 26.2 and later show no picture");
}

#[cfg(unix)]
#[test]
fn sign_release_signs_notarizes_and_builds_dmg() {
    let h = AppleSigning::new();
    let clone = h.clone("clone");
    std::fs::write(clone.join("packaging/macos/dmg/DS_Store"), b"window of the working tree").unwrap();
    let (ok, text) = h.run(&clone, &["--apple-identity", "Developer ID Application: Test (TEAM123)"], &[]);
    assert!(ok, "{text}");
    assert!(h.published(), "{text}");
    let uploaded = h.path("uploaded");

    // Both the notarized .dmg and re-signed .tar.gz are uploaded and listed in SHA256SUMS.
    let sums = std::fs::read_to_string(uploaded.join("SHA256SUMS")).unwrap();
    let listed: Vec<&str> = sums.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    assert_eq!(listed, ["Khairan-9.9.9-macos-arm64.dmg", "Khairan-9.9.9-macos-arm64.tar.gz", "khairan_9.9.9_amd64.deb", "install.sh"]);
    assert!(uploaded.join("Khairan-9.9.9-macos-arm64.dmg").is_file());
    assert!(uploaded.join("Khairan-9.9.9-macos-arm64.tar.gz").is_file());

    // Verify inside-out signing order (helpers before app bundle, never --deep on signing),
    // notarization, stapling, and .dmg creation.
    let calls = h.calls();
    let audio_pos = calls.find("khairan-audio").expect("signed khairan-audio");
    let llm_pos = calls.find("khairan-llm").expect("signed khairan-llm");
    let app_pos = calls
        .find("--sign Developer ID Application: Test (TEAM123) ")
        .and_then(|_| calls.find("Khairan.app\n"))
        .expect("signed Khairan.app");
    assert!(audio_pos < app_pos && llm_pos < app_pos, "helpers must be signed before app bundle:\n{calls}");
    // The archive predates the CLI inside the app: the standalone one is copied there, signed
    // before the bundle like the standalone CLI (without the app's entitlements), and ships in
    // both the .tar.gz and the .dmg.
    assert!(text.contains("Adding the khairan CLI to Khairan.app/Contents/MacOS"), "{text}");
    let bundled_sign = calls
        .lines()
        .find(|l| l.starts_with("codesign --force") && l.ends_with("Khairan.app/Contents/MacOS/khairan"))
        .unwrap_or_else(|| panic!("bundled CLI not signed:\n{calls}"));
    assert!(!bundled_sign.contains("--entitlements"), "{bundled_sign}");
    assert!(calls.find(bundled_sign).unwrap() < app_pos, "the bundled CLI is signed before the app bundle:\n{calls}");
    assert!(calls.lines().any(|l| l.starts_with("codesign --verify") && l.ends_with("Khairan.app/Contents/MacOS/khairan")), "{calls}");
    assert!(calls.contains("dmg: ./Khairan.app/Contents/MacOS/khairan\n"), "the .dmg holds the CLI inside the app:\n{calls}");
    assert!(!calls.contains("dmg: ./khairan\n"), "the .dmg holds no standalone CLI:\n{calls}");
    let listed = Command::new("tar").arg("-tzf").arg(uploaded.join("Khairan-9.9.9-macos-arm64.tar.gz")).output().unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    for entry in ["Khairan.app/Contents/MacOS/khairan", "khairan"] {
        assert!(listed.lines().any(|l| l == entry), "{entry} missing from the signed archive:\n{listed}");
    }
    assert!(!calls.contains("codesign --force --deep"), "never use --deep when Developer ID signing:\n{calls}");
    assert!(calls.contains("xcrun notarytool submit") && calls.contains("--keychain-profile test-prof --wait"), "{calls}");
    assert!(calls.contains("xcrun stapler staple") && calls.contains("xcrun stapler validate"), "{calls}");
    assert!(calls.contains("hdiutil create -volname Khairan -srcfolder "), "the Finder finds the picture by the volume's name:\n{calls}");
    assert_eq!(top_of_the_dmg(&calls), [".DS_Store", ".background.tiff", "Applications", "Khairan.app"], "{calls}");
    assert!(calls.contains("dmg window: window of the tag\n"), "the window is the tag's, not the working tree's:\n{calls}");
    assert!(calls.contains("spctl --assess --type execute"), "{calls}");
    assert!(!calls.lines().any(|l| l.starts_with("make ")), "a release builds nothing:\n{calls}");
}

#[cfg(unix)]
#[test]
fn sign_release_runs_again_after_a_partial_run() {
    // A first run uploads the Developer-ID-signed archive over the attested one and removes its
    // stale bundle, then fails to publish ("Signed, not published" in RELEASING.md). Someone also
    // deleted the .deb's bundle from the draft.
    let identity = ["--apple-identity", "Developer ID Application: Test (TEAM123)"];
    let h = AppleSigning::new();
    let clone = h.clone("clone");
    let (ok, text) = h.run(&clone, &identity, &[("FAKE_PUBLISH_FAILS", "1")]);
    assert!(!ok && text.contains("publishing failed") && !h.published(), "{text}");
    let tar = AppleSigning::TAR;
    let draft = h.path("draft");
    assert!(!draft.join(format!("{tar}.sigstore.json")).exists(), "{text}");
    assert_ne!(std::fs::read(draft.join(tar)).unwrap(), std::fs::read(h.path("attested").join(tar)).unwrap(), "{text}");
    assert!(clone.join(".git/khairan-release/v9.9.9").join(tar).is_file(), "the attested archive is kept for a rerun");
    std::fs::remove_file(draft.join(format!("{}.sigstore.json", AppleSigning::DEB))).unwrap();
    let partial = h.path("draft-after-partial-run");
    assert!(Command::new("cp").arg("-R").arg(&draft).arg(&partial).status().unwrap().success());

    // Run again from the same clone: the kept original is verified and signed again, the .deb's
    // attestation comes from GitHub.
    std::fs::remove_file(h.path("calls.log")).unwrap();
    let (ok, text) = h.run(&clone, &identity, &[]);
    assert!(ok && h.published(), "{text}");
    assert!(text.contains("signed by an earlier run: using the original it kept"), "{text}");
    let calls = h.calls();
    assert!(calls.contains(&format!("gh attestation verify {} bundle=\n", AppleSigning::DEB)), "{calls}");
    assert!(calls.contains("xcrun notarytool submit"), "signed and notarized again:\n{calls}");
    let sums = std::fs::read_to_string(draft.join("SHA256SUMS")).unwrap();
    assert!(sums.lines().any(|l| l.ends_with(&format!("  {tar}"))), "{sums}");
    assert!(!clone.join(".git/khairan-release/v9.9.9").exists(), "the kept archive goes once published");

    // From another clone, which kept nothing: the original comes from the Release workflow run.
    std::fs::remove_dir_all(&draft).unwrap();
    assert!(Command::new("cp").arg("-R").arg(&partial).arg(&draft).status().unwrap().success());
    let other = h.clone("other-clone");
    let (ok, text) = h.run(&other, &identity, &[]);
    assert!(!ok && text.contains(&format!("{tar} was not built by the Release workflow")) && !h.published(), "{text}");
    let (ok, text) = h.run(&other, &identity, &[("FAKE_RUN", "42")]);
    assert!(ok && h.published(), "{text}");
    assert!(text.contains("downloading the original from workflow run 42"), "{text}");
}

#[cfg(unix)]
#[test]
fn sign_release_picks_a_developer_id_listed_twice_by_its_hash() {
    // The same certificate in the login and System keychains: two lines, one SHA-1.
    let hash = "0123456789ABCDEF0123456789ABCDEF01234567";
    let h = AppleSigning::new();
    let identities = format!(
        "  1) {hash} \"Developer ID Application: Test (TEAM123)\"\n  2) 89ABCDEF0123456789ABCDEF0123456789ABCDEF \"Apple Development: Test (DEV456)\"\n  3) {hash} \"Developer ID Application: Test (TEAM123)\"\n     3 valid identities found\n"
    );
    std::fs::write(h.path("identities"), identities).unwrap();
    let clone = h.clone("clone");
    let (ok, text) = h.run(&clone, &[], &[]);
    assert!(ok && h.published(), "{text}");
    assert!(text.contains(&format!("\"Developer ID Application: Test (TEAM123) ({hash})\"")), "{text}");
    let calls = h.calls();
    let signs: Vec<&str> = calls.lines().filter(|l| l.contains("--sign ")).collect();
    assert!(!signs.is_empty() && signs.iter().all(|l| l.contains(&format!("--sign {hash} "))), "codesign gets the hash:\n{calls}");

    // Two different certificates: the maintainer picks one.
    let h = AppleSigning::new();
    let identities = format!(
        "  1) {hash} \"Developer ID Application: Test (TEAM123)\"\n  2) FEDCBA9876543210FEDCBA9876543210FEDCBA98 \"Developer ID Application: Test (TEAM123)\"\n     2 valid identities found\n"
    );
    std::fs::write(h.path("identities"), identities).unwrap();
    let clone = h.clone("clone");
    let (ok, text) = h.run(&clone, &[], &[]);
    assert!(!ok && text.contains("multiple \"Developer ID Application\" certificates"), "{text}");
    assert!(text.contains(hash) && text.contains("FEDCBA9876543210FEDCBA9876543210FEDCBA98"), "{text}");
    assert_eq!(std::fs::read_dir(h.path("uploaded")).unwrap().count(), 0, "{text}");
}

/// `sign-release.sh --local`: the release's Apple steps on a build of the working tree, before
/// any tag. Same signing (inside-out, the CLI inside the app included), notarization, stapling,
/// Gatekeeper check and .dmg as a release, and nothing of a release: no `gh`, no SSH signature, no
/// SHA256SUMS, no tag, no kept archive.
#[cfg(unix)]
#[test]
fn sign_release_local_builds_a_notarized_dmg_of_the_working_tree() {
    let h = AppleSigning::new();
    let hash = "0123456789ABCDEF0123456789ABCDEF01234567";
    std::fs::write(
        h.path("identities"),
        format!("  1) {hash} \"Developer ID Application: Test (TEAM123)\"\n     1 valid identities found\n"),
    )
    .unwrap();
    let clone = h.clone("clone");
    let (ok, text) = h.run_local(&clone, &[]);
    assert!(ok, "{text}");

    let commit = AppleSigning::short_commit(&clone);
    let dmg = format!("Khairan-9.9.9-local-{commit}-macos-arm64.dmg");
    assert!(clone.join("dist").join(&dmg).is_file(), "{text}");
    assert_eq!(std::fs::read_dir(clone.join("dist")).unwrap().count(), 1, "only the .dmg goes to dist/");
    // git names the folder by its real path (/private/var/… on macOS for a temporary folder).
    assert!(text.contains("Built: /") && text.contains(&format!("/clone/dist/{dmg}\n")), "{text}");
    assert!(text.contains("xattr -w com.apple.quarantine \"0081;$(printf %x $(date +%s));Safari;\""), "{text}");
    assert!(text.contains("replaces /Applications/Khairan.app"), "{text}");

    let calls = h.calls();
    assert!(calls.starts_with("make app cli\n"), "built as release.yml does, before anything is signed:\n{calls}");
    // The shared identity selection: the hash of the one Developer ID.
    let developer_id: Vec<&str> = calls.lines().filter(|l| l.starts_with("codesign --force") && !l.contains("--sign - ")).collect();
    assert!(!developer_id.is_empty() && developer_id.iter().all(|l| l.contains(&format!("--sign {hash} "))), "{calls}");
    assert!(!developer_id.iter().any(|l| l.contains("--deep")), "never --deep with Developer ID:\n{calls}");
    // Ad hoc first, as the release archive is, then inside-out: helpers and the CLI inside the app
    // (without the app's entitlements) before the app.
    let line = |pred: &dyn Fn(&str) -> bool| calls.lines().position(pred).unwrap_or_else(|| panic!("missing call:\n{calls}"));
    let ad_hoc = line(&|l| l.starts_with("codesign --force --deep") && l.contains("--sign - ") && l.ends_with("Khairan.app"));
    let audio = line(&|l| l.contains(&format!("--sign {hash} ")) && l.ends_with("Contents/MacOS/khairan-audio"));
    let bundled = line(&|l| l.contains(&format!("--sign {hash} ")) && l.ends_with("Contents/MacOS/khairan"));
    let app = line(&|l| l.contains(&format!("--sign {hash} ")) && l.ends_with("Khairan.app"));
    assert!(ad_hoc < audio && audio < app && bundled < app, "{calls}");
    assert!(!calls.lines().nth(bundled).unwrap().contains("--entitlements"), "{calls}");
    assert!(
        calls.contains("dmg: ./Khairan.app/Contents/MacOS/khairan\n") && calls.contains("dmg: ./Khairan.app/Contents/MacOS/khairan-llm\n"),
        "{calls}"
    );
    assert!(calls.contains("dmg: ./Khairan.app/Contents/Resources/NOTICE.md\n"), "{calls}");
    assert!(!calls.contains("dmg: ./khairan\n"), "{calls}");
    assert_eq!(calls.matches("xcrun notarytool submit").count(), 2, "the app and the .dmg are notarized:\n{calls}");
    assert!(calls.contains("--keychain-profile test-prof --wait"), "{calls}");
    assert!(calls.contains("xcrun stapler staple") && calls.contains("xcrun stapler validate"), "{calls}");
    assert!(calls.contains("spctl --assess --type execute"), "{calls}");
    assert!(calls.contains("hdiutil create -volname Khairan -srcfolder "), "{calls}");
    assert_eq!(top_of_the_dmg(&calls), [".DS_Store", ".background.tiff", "Applications", "Khairan.app"], "{calls}");
    assert!(calls.lines().any(|l| l.starts_with("codesign --force --timestamp --sign") && l.ends_with(&dmg)), "{calls}");

    // Nothing of a release.
    assert!(!calls.lines().any(|l| l.starts_with("gh ")), "no GitHub call:\n{calls}");
    assert_eq!(std::fs::read_dir(h.path("uploaded")).unwrap().count(), 0);
    assert!(!h.published() && !clone.join(".git/khairan-release").exists());
    let tags = test_git(&clone).args(["tag", "--list"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&tags.stdout), "v9.9.9\n");
    let status = test_git(&clone).args(["status", "--porcelain"]).output().unwrap();
    assert!(status.stdout.is_empty(), "the build and the .dmg leave the working tree clean:\n{}", String::from_utf8_lossy(&status.stdout));

    // Release options have no place here.
    for args in [&["9.9.9"][..], &["--yes"], &["--skip-apple-sign"], &["--key", "k"]] {
        let (ok, text) = h.run_local(&clone, args);
        assert!(!ok && text.contains("is for a release, not --local"), "{args:?}: {text}");
    }
    let (ok, text) = h.run(&clone, &["--out", "x"], &[]);
    assert!(!ok && text.contains("go with --local"), "{text}");
}

#[cfg(unix)]
#[test]
fn sign_release_local_refuses_uncommitted_changes_unless_allowed() {
    let h = AppleSigning::new();
    let clone = h.clone("clone");
    std::fs::write(clone.join("NOTICE.md"), b"Changed").unwrap();
    let identity = ["--apple-identity", "Developer ID Application: Test (TEAM123)"];
    let (ok, text) = h.run_local(&clone, &identity);
    assert!(!ok && text.contains("uncommitted changes") && text.contains("--allow-dirty"), "{text}");
    assert!(h.calls().is_empty(), "refused before building or signing anything:\n{}", h.calls());
    assert!(!clone.join("dist").exists());

    let (ok, text) = h.run_local(&clone, &[&identity[..], &["--allow-dirty"]].concat());
    assert!(ok, "{text}");
    let commit = AppleSigning::short_commit(&clone);
    assert!(clone.join(format!("dist/Khairan-9.9.9-local-{commit}-dirty-macos-arm64.dmg")).is_file(), "{text}");
}

#[cfg(unix)]
#[test]
fn sign_release_local_signs_an_app_already_built() {
    use std::os::unix::fs::PermissionsExt;
    let h = AppleSigning::new();
    let clone = h.clone("clone");
    let macos = h.path("built/Khairan.app/Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    for b in ["khairan-app", "khairan-audio", "khairan-llm"] {
        std::fs::write(macos.join(b), format!("#!/bin/sh\necho '{b} 9.9.9'\n")).unwrap();
        std::fs::set_permissions(macos.join(b), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let identity = ["--apple-identity", "Developer ID Application: Test (TEAM123)"];
    // No CLI inside that app and no release build of it.
    let (ok, text) = h.run_local(&clone, &[&identity[..], &["--app", "built/Khairan.app"]].concat());
    assert!(!ok && text.contains("no khairan CLI"), "{text}");

    std::fs::write(macos.join("khairan"), "#!/bin/sh\necho 'khairan 9.9.9'\n").unwrap();
    std::fs::set_permissions(macos.join("khairan"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_file(h.path("calls.log")).ok();
    let (ok, text) = h.run_local(&clone, &[&identity[..], &["--app", "built/Khairan.app", "--out", "out"]].concat());
    assert!(ok, "{text}");
    let commit = AppleSigning::short_commit(&clone);
    assert!(h.path(&format!("out/Khairan-9.9.9-local-{commit}-macos-arm64.dmg")).is_file(), "{text}");
    let calls = h.calls();
    assert!(!calls.lines().any(|l| l.starts_with("make ")), "not rebuilt:\n{calls}");
    assert!(calls.contains("dmg: ./Khairan.app/Contents/MacOS/khairan\n") && calls.contains("xcrun stapler validate"), "{calls}");
    assert!(!h.path("built/Khairan.app/Contents/Resources").exists(), "the given bundle is left as it was");
}

/// `--local` stages what release.yml's Package step archives, and a release packs the signed
/// archive again with the same files: one list for the script, equal to the workflow's.
#[test]
fn local_dmg_stages_the_release_archive_layout() {
    let release = include_str!("../../../../.github/workflows/release.yml");
    let sign = include_str!("../../../../scripts/sign-release.sh");
    let workflow = release
        .lines()
        .find_map(|l| l.trim().strip_prefix(r#"tar -C dist/pkg -czf "dist/$FILE" "#))
        .expect("release.yml archives dist/pkg");
    let script =
        sign.lines().find_map(|l| l.strip_prefix("MACOS_ARCHIVE_FILES=\"")).and_then(|l| l.strip_suffix('"')).expect("MACOS_ARCHIVE_FILES");
    assert_eq!(script, workflow);
    assert!(sign.contains(r#"tar -C "$TMP/macos" -czf "$TMP/$MACOS_TAR" $MACOS_ARCHIVE_FILES"#));
    assert!(sign.contains("    make app cli\n") && release.contains("run: make app cli\n"), "--local builds as release.yml does");
    assert!(include_str!("../../../../.gitignore").lines().any(|l| l == "/dist/"), "dist/ (the local .dmg) is never committed");
}

#[test]
fn install_script_preserves_apple_developer_id_signature() {
    assert!(
        INSTALL_SCRIPT.contains("Authority=Developer ID Application:") && INSTALL_SCRIPT.contains("APPLE_SIGNED=1"),
        "install.sh must keep a valid Apple Developer ID signature instead of overwriting it with local-signing.sh"
    );
    assert!(
        INSTALL_SCRIPT.contains("FIRST_KHAIRAN=2.0.0")
            && INSTALL_SCRIPT.contains("Khairan-$VERSION-macos-arm64.tar.gz")
            && INSTALL_SCRIPT.contains("khairan_${VERSION}_amd64.deb"),
        "install.sh must download Khairan assets from 2.0.0 onwards while keeping 1.x compatibility"
    );
}

/// The macOS packages carry the CLI inside the app (`Khairan.app/Contents/MacOS/khairan`), put
/// there before the app is signed, so the .dmg (Khairan.app only) has it too; the release
/// archive keeps the standalone copy install.sh and the 1.x updater use. Never through
/// `bundle.externalBin`, which would also put it in the .deb (it ships /usr/bin/khairan).
#[test]
fn macos_packages_bundle_the_cli_inside_the_app() {
    let release = include_str!("../../../../.github/workflows/release.yml");
    let pos = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("missing: {needle}"));
    let copy = pos(release, "cp target/release/khairan dist/pkg/Khairan.app/Contents/MacOS/khairan\n");
    assert!(copy < pos(release, "codesign --force --deep"), "copied before the app is signed");
    assert!(release.contains("cp target/release/khairan dist/pkg/\n"), "the standalone CLI stays in the archive");
    assert!(release.contains("dist/pkg/Khairan.app/Contents/MacOS/khairan --version"));
    assert!(release.contains("Khairan.app/Contents/Resources/NOTICE.md Khairan.app/Contents/MacOS/khairan; do"));

    let makefile = include_str!("../../../../Makefile");
    let copy = pos(makefile, "cp target/release/khairan \"$(APP_DIR)/Khairan.app/Contents/MacOS/khairan\"");
    assert!(copy < pos(makefile, "codesign --force --deep"), "copied before the app is signed");

    let conf: serde_json::Value = serde_json::from_str(include_str!("../../../../app/src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(conf["bundle"]["externalBin"], serde_json::json!(["binaries/khairan-audio", "binaries/khairan-llm"]));

    let sign = include_str!("../../../../scripts/sign-release.sh");
    assert!(sign.contains(r#"BUNDLED_CLI="$APP/Contents/MacOS/khairan""#) && sign.contains(r#"cp "$CLI" "$BUNDLED_CLI""#));
}

/// The body of the shell function `name` in `script`, from its first line to its closing brace.
#[cfg(unix)]
fn shell_function<'a>(script: &'a str, name: &str) -> &'a str {
    let start = script.find(&format!("\n{name}() {{\n")).unwrap_or_else(|| panic!("no {name}()"));
    let end = script[start..].find("\n}\n").map(|i| start + i + 3).unwrap_or_else(|| panic!("{name}() is not closed"));
    &script[start..end]
}

/// macOS: the `khairan` command is the CLI inside the app, so an update of the app by the .dmg or
/// Homebrew updates it too (#1661). An archive from before 2.0.0 has none there: its own is copied.
#[cfg(unix)]
#[test]
fn the_installed_command_is_the_cli_inside_the_app() {
    let d = tempfile::tempdir().unwrap();
    let (app, bin) = (d.path().join("My apps/Khairan.app"), d.path().join("bin"));
    let bundled = app.join("Contents/MacOS/khairan");
    std::fs::create_dir_all(bundled.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let standalone = d.path().join("standalone");
    std::fs::write(&standalone, "standalone").unwrap();
    let command = bin.join("khairan");
    let script = format!("set -eu\n{}\ninstall_cli \"$@\"\n", shell_function(INSTALL_SCRIPT, "install_cli"));
    let run = || {
        let out = Command::new("sh").args(["-c", &script, "sh"]).args([&app, &standalone, &bin]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };

    // No CLI in the app: a copy.
    run();
    assert!(std::fs::symlink_metadata(&command).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&command).unwrap(), "standalone");

    // One in the app: the link takes the place of the copy, and stays the same the next time.
    std::fs::copy(&standalone, &bundled).unwrap();
    std::fs::write(&bundled, "bundled").unwrap();
    std::fs::set_permissions(&bundled, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    for _ in 0..2 {
        run();
        assert_eq!(std::fs::read_link(&command).unwrap(), bundled);
    }

    // Back to a version without one: a copy again, never written through the link.
    let elsewhere = d.path().join("elsewhere");
    std::fs::rename(&bundled, &elsewhere).unwrap();
    std::fs::remove_file(&command).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &command).unwrap();
    run();
    assert!(std::fs::symlink_metadata(&command).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "bundled");

    let pos = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("missing: {needle}"));
    assert!(pos(INSTALL_SCRIPT, r#"mv "$NEW" "$APP_DIR/Khairan.app""#) < pos(INSTALL_SCRIPT, "\ninstall_cli "));
    // `make install` too: a plain `cp` over the link would write into the app it has just signed.
    let makefile = include_str!("../../../../Makefile");
    let link = pos(makefile, r#"/Khairan.app/Contents/MacOS/khairan" "$(BIN_DIR)/khairan""#);
    let copy = pos(makefile, "cp target/release/khairan $(BIN_DIR)/khairan");
    assert!(pos(makefile, "Signed with $$ID") < link && link < copy);
    let mac = makefile[..link].rfind("ifeq ($(UNAME),Darwin)\n").unwrap();
    assert!(!makefile[mac..link].contains("\nelse\n") && makefile[link..copy].contains("\nelse\n"), "the copy is for Linux alone");
}

/// Installing Khairan.app removes Sténo 1.x's app next to it, and only that one: install.sh and
/// `make install` (scripts/remove-steno-app.sh) share the same function, called once Khairan.app
/// is in place. A `Steno.app` with another bundle identifier stays, and so does a running Sténo:
/// it is never quit (AGENTS.md rule 4: it may be recording, and a quit from outside skips its
/// "meeting in progress" question).
#[cfg(unix)]
#[test]
fn installing_khairan_removes_steno_1_x_s_app_and_nothing_else() {
    let script = include_str!("../../../../scripts/remove-steno-app.sh");
    assert_eq!(shell_function(INSTALL_SCRIPT, "remove_steno_app"), shell_function(script, "remove_steno_app"));
    for text in [INSTALL_SCRIPT, script] {
        assert!(!text.contains("osascript") && !text.contains("STENO_QUIT"), "Sténo 1.x is never quit");
    }
    let pos = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("missing: {needle}"));
    assert!(pos(INSTALL_SCRIPT, r#"mv "$NEW" "$APP_DIR/Khairan.app""#) < pos(INSTALL_SCRIPT, r#"remove_steno_app "$APP_DIR""#));
    // Sténo 1.x's CLI name keeps running the new CLI (agents that declared `steno mcp`).
    assert!(INSTALL_SCRIPT.contains(r#"ln -sf khairan "$BIN_DIR/steno""#));
    let makefile = include_str!("../../../../Makefile");
    assert!(pos(makefile, "Signed with $$ID") < pos(makefile, r#"@sh scripts/remove-steno-app.sh "$(APP_DIR)""#));
    assert!(makefile.contains("ln -sf khairan $(BIN_DIR)/steno"));

    let d = tempfile::tempdir().unwrap();
    let bundle = |dir: &Path, name: &str, id: &str| {
        let contents = dir.join(name).join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        std::fs::write(
            contents.join("Info.plist"),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>
"#
            ),
        )
        .unwrap();
    };
    let run = |dir: &Path| {
        let out = Command::new("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/remove-steno-app.sh"))
            .arg(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    // Nothing to remove: nothing said.
    let empty = d.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(run(&empty), "");

    // Another app named Steno.app: left as it is.
    let other = d.path().join("other");
    bundle(&other, "Steno.app", "org.example.steno");
    bundle(&other, "Khairan.app", "app.khairan.app");
    let said = run(&other);
    assert!(other.join("Steno.app").is_dir() && said.contains("is not Sténo 1.x"), "{said}");

    // Sténo 1.x's app (not running): removed, Khairan.app kept. Its bundle identifier is read
    // with macOS's PlistBuddy.
    if cfg!(target_os = "macos") {
        let old = d.path().join("old");
        bundle(&old, "Steno.app", "app.getsteno.steno");
        bundle(&old, "Khairan.app", "app.khairan.app");
        let said = run(&old);
        assert!(!old.join("Steno.app").exists(), "{said}");
        assert!(old.join("Khairan.app").is_dir());
        assert!(said.contains("Removed Sténo 1.x"), "{said}");

        // Running (it may be recording a meeting): never quit, left in place with what to do.
        use std::os::unix::fs::PermissionsExt;
        let running = d.path().join("running");
        bundle(&running, "Steno.app", "app.getsteno.steno");
        let exe = running.join("Steno.app/Contents/MacOS/steno-app");
        std::fs::write(&exe, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = Command::new(&exe).spawn().unwrap();
        let said = run(&running);
        let alive = child.try_wait().unwrap().is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(alive, "the running Sténo is not quit");
        assert!(exe.is_file(), "a running Sténo is left in place: {said}");
        assert!(said.contains("Sténo 1.x is running") && said.contains("quit Sténo, then delete"), "{said}");
    }
}
