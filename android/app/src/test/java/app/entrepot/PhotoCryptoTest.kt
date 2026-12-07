package app.entrepot

import app.entrepot.data.PhotoCrypto
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File

class PhotoCryptoTest {
    private fun enc(plain: ByteArray, key: PhotoCrypto.Key, prefix: ByteArray, chunk: Int): ByteArray =
        ByteArrayOutputStream().also { PhotoCrypto.encrypt(plain.inputStream(), plain.size.toLong(), it, key, prefix, chunk) }.toByteArray()

    @Test fun roundTripSizesAndDeterminism() {
        val key = PhotoCrypto.derive("secret", ByteArray(16) { 7 }, 1000)
        val prefix = ByteArray(8) { 9 }
        for (len in listOf(0, 1, 1023, 1024, 1025, 5000)) {
            val plain = ByteArray(len) { (it * 31 % 251).toByte() }
            val e = enc(plain, key, prefix, 1024)
            assertEquals(PhotoCrypto.encryptedSize(len.toLong(), 1024), e.size.toLong())
            assertArrayEquals(e, enc(plain, key, prefix, 1024)) // même résultat : empreinte puis envoi
            assertArrayEquals(plain, PhotoCrypto.decrypt(e, "secret"))
            assertTrue(runCatching { PhotoCrypto.decrypt(e, "faux") }.isFailure)
        }
    }

    /** Fichier lu par le test Rust de l'ordinateur (`photos::tests::decrypts_what_the_phone_wrote`). */
    @Test fun vectorForTheComputer() {
        val plain = ByteArray(3000) { (it % 256).toByte() }
        val e = enc(plain, PhotoCrypto.derive("photos-test", ByteArray(16) { (it + 1).toByte() }, 1000), ByteArray(8) { (it * 3).toByte() }, 1024)
        val dir = File("../../bureau/tests/testdata")
        if (dir.isDirectory) File(dir, "photo-telephone.jpg.chiffre").writeBytes(e)
        assertArrayEquals(plain, PhotoCrypto.decrypt(e, "photos-test"))
    }
}

class NotesTest {
    @Test fun readable() {
        val n = (10 downTo 1).joinToString("\n\n") { "Version 1.0.$it\n- **Nouveau** $it\n\n**À télécharger**\n- Mac : x.zip" }
        val r = app.entrepot.ui.readableNotes(n)
        assertTrue(r.startsWith("Version 1.0.10\n• Nouveau 10"))
        assertTrue("x.zip" !in r && "**" !in r && "1.0.6" !in r)
        assertTrue(r.endsWith("… et 6 versions plus anciennes."))
    }
}
