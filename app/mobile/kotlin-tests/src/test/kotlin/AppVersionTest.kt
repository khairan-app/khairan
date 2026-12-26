import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The version of the Android and Wear OS apps (`gen/android/buildSrc`): the project's, and a number that only grows. */
class AppVersionTest {
    private fun cargo(version: String) = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"$version\"\nedition = \"2024\"\n\n[workspace.dependencies]\nserde = { version = \"1\" }\n"

    private fun code(version: String, testBuild: String? = null) = appVersion(cargo(version), testBuild).code

    @Test
    fun theNameIsTheProjectsVersion() {
        assertEquals("2.1.3", appVersion(cargo("2.1.3"), null).name)
        // The project's own `Cargo.toml`, from where these tests run (`plugin/android`).
        val own = appVersion(File("../../../../Cargo.toml").readText(), null)
        assertTrue(own.name, Regex("""\d+\.\d+\.\d+""").matches(own.name))
    }

    @Test
    fun aLaterVersionHasAHigherNumber() {
        val versions = listOf("1.2.0", "2.0.0", "2.0.1", "2.0.999", "2.1.0", "2.99.999", "3.0.0", "10.0.0")
        assertEquals(versions.map { code(it) }.sorted().distinct(), versions.map { code(it) })
    }

    @Test
    fun testBuildsOfAVersionComeAfterThePreviousReleaseAndBeforeItsOwn() {
        val builds = listOf(code("2.0.0"), code("2.0.1", "0"), code("2.0.1", "1"), code("2.0.1", "98"), code("2.0.1"))
        assertEquals(builds.sorted().distinct(), builds)
        assertThrows(IllegalArgumentException::class.java) { code("2.0.1", "99") }
        assertThrows(IllegalArgumentException::class.java) { code("2.0.1", "-1") }
        assertThrows(IllegalArgumentException::class.java) { code("2.0.1", "beta") }
    }

    @Test
    fun theNumberStaysWhatGooglePlayTakes() {
        // The watch adds 1 000 000 000 to the phone's (`watch/wear/build.gradle.kts`), and Google Play stops at 2 100 000 000.
        assertTrue(code("99.99.999") < 1_000_000_000)
        for (version in listOf("100.0.0", "2.100.0", "2.0.1000")) {
            assertThrows(IllegalArgumentException::class.java) { code(version) }
        }
    }
}
