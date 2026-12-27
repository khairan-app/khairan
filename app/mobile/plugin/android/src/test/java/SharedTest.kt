package app.khairan.phone

import java.io.ByteArrayInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SharedTest {
    private val dir = File.createTempFile("shares", "").apply { delete(); mkdirs() }
    private val us = "app.khairan.mobile"

    @Test
    fun onlyAnotherAppsContentIsRead() {
        assertTrue(mayRead("content", "com.example.photos.provider", "com.example.photos", us))
        // Its own files, asked for by another app.
        assertFalse(mayRead("content", "app.khairan.mobile.fileprovider", us, us))
        assertFalse(mayRead("content", "0@app.khairan.mobile.fileprovider", null, us))
        assertFalse(mayRead("content", "app.khairan.mobile.androidx-startup", null, us))
        assertFalse(mayRead("content", "autre.nom", us, us))
        assertFalse(mayRead("file", "", null, us))
        assertFalse(mayRead("android.resource", "com.example", "com.example", us))
        assertFalse(mayRead(null, null, null, us))
    }

    @Test
    fun aNameStaysAName() {
        assertEquals("dehors.txt", sharedName("../../dehors.txt", null))
        assertEquals("dehors.txt", sharedName("..\\..\\dehors.txt", null))
        assertEquals("a b.jpg", sharedName("a\u0000 b.jpg", null))
        assertEquals("fichier", sharedName("..", null))
        assertEquals("fichier.jpg", sharedName(null, "jpg"))
        assertEquals("image.png", sharedName("image", "png"))
        val long = sharedName("é".repeat(400) + ".pdf", null)
        assertTrue(long.endsWith(".pdf") && long.toByteArray().size <= 200)
    }

    @Test
    fun theFilesOfTheImportMayBeLargerThanAnAttachment() {
        assertEquals(20L * 1024 * 1024, mostBytes("photo.jpg"))
        assertEquals(256L * 1024 * 1024, mostBytes("Notes.ZIP"))
    }

    @Test
    fun aCopyStopsAtTheLimit() {
        val to = File(dir, "a")
        assertEquals(null, copyBounded({ ByteArrayInputStream(ByteArray(10)) }, to, 10, 1000))
        assertEquals(10L, to.length())
        assertEquals("too_big", copyBounded({ ByteArrayInputStream(ByteArray(11)) }, to, 10, 1000))
        assertFalse("nothing half copied stays", to.exists())
    }

    @Test
    fun aStreamThatFailsOrNeverEndsDoesNotHoldTheApp() {
        val to = File(dir, "b")
        assertEquals("unreadable", copyBounded({ throw IOException("gone") }, to, 10, 1000))
        assertEquals("unreadable", copyBounded({ throw SecurityException("no") }, to, 10, 1000))
        assertEquals("unreadable", copyBounded({ null }, to, 10, 1000))
        assertEquals("no_room", copyBounded({ throw IOException("write failed: ENOSPC (No space left on device)") }, to, 10, 1000))
        val mute = object : InputStream() {
            override fun read(): Int {
                Thread.sleep(60_000)
                return -1
            }
        }
        val from = System.currentTimeMillis()
        assertEquals("unreadable", copyBounded({ mute }, to, 10, 200))
        assertTrue(System.currentTimeMillis() - from < 5_000)
    }

    @Test
    fun theShareIsSeenOnlyOnceWhole() {
        val share = SharedFolder.begin(dir, 1_700_000_000_000)
        assertTrue(share.folder.name.endsWith(".part"))
        File(share.of(0), "a.txt").writeText("x")
        share.keep("a.txt", null)
        share.keep("film.mov", "too_big")
        val whole = share.end("Sujet", "Texte", true, 2)
        assertEquals(dir, whole.parentFile)
        assertFalse(whole.name.contains('.'))
        assertTrue(whole.name.startsWith("1700000000000-"))
        val json = JSONObject(File(whole, "share.json").readText())
        assertEquals(listOf("Sujet", "Texte"), listOf(json.getString("title"), json.getString("text")))
        assertEquals(true, json.getBoolean("show"))
        assertEquals(2, json.getInt("more"))
        val items = json.getJSONArray("items")
        assertEquals("0/a.txt", items.getJSONObject(0).getString("file"))
        assertEquals("too_big", items.getJSONObject(1).getString("error"))
    }
}
