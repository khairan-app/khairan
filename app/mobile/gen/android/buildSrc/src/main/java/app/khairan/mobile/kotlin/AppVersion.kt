/** What the Android and Wear OS apps say of their version. */
class AppVersion(val name: String, val code: Int)

/**
 * The project's version, from the root `Cargo.toml`, and Android's number for it: `2.1.3` gives 20 100 399, two digits each for
 * the minor and the last two, three for the patch. A release ends in 99; a test build of that version takes 0 to 98, so it
 * installs over the release before and the release installs over it. Tested by `app/mobile/kotlin-tests`.
 */
fun appVersion(cargoToml: String, testBuild: String?): AppVersion {
    val own = cargoToml.substringAfter("[workspace.package]").substringBefore("\n[")
    val found = Regex("""(?m)^version = "(\d+)\.(\d+)\.(\d+)"""").find(own)
    requireNotNull(found) { "no version X.Y.Z under [workspace.package] in Cargo.toml" }
    val (major, minor, patch) = found.destructured.toList().map(String::toInt)
    require(major <= 99 && minor <= 99 && patch <= 999) { "no Android version code for $major.$minor.$patch" }
    val build = if (testBuild.isNullOrEmpty()) 99 else requireNotNull(testBuild.toIntOrNull()?.takeIf { it in 0..98 }) {
        "a test build is numbered 0 to 98, not $testBuild"
    }
    return AppVersion("$major.$minor.$patch", major * 10_000_000 + minor * 100_000 + patch * 100 + build)
}
