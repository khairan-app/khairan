import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The names by which a phone and a Wear OS watch find each other. They run from `plugin/android`, as the plugin's own tests do. */
class WatchLinkTest {
    private val phone = File("src/main")
    private val watch = File("../../watch/wear/src/main")

    private fun File.found(pattern: String) = Regex(pattern).findAll(readText()).map { it.groupValues[1] }.toList()

    private fun said(app: File) = File(app, "res/values/wear.xml").found("<item>([^<]+)</item>")

    @Test
    fun eachLooksForTheNameTheOtherSays() {
        val asked = """getCapability\("([^"]+)""""
        assertEquals(File(phone, "java/Wrist.kt").found(asked), said(watch))
        assertEquals(File(watch, "java/app/PhoneLink.kt").found(asked), said(phone))
    }

    /** `tools:keep` written anywhere but in `res/raw` is not read, and the name is taken out of a release build. */
    @Test
    fun aReleaseBuildKeepsTheNames() {
        for (app in listOf(phone, watch)) {
            val kept = File(app, "res/raw").listFiles().orEmpty().flatMap { it.found("""tools:keep="([^"]+)"""") }
            assertTrue("$app: $kept", "@array/android_wear_capabilities" in kept)
        }
    }
}
