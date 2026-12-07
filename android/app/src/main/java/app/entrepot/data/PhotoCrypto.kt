package app.entrepot.data

import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Chiffrement des photos sur le téléphone, avant l'envoi : l'ordinateur ne les voit jamais en clair.
 * Même format que `bureau/src/photos.rs` (qui sait les déchiffrer avec le mot de passe) :
 * `ENTPHOT1` | itérations | sel (16) | taille de bloc | préfixe de nonce (8), puis des blocs AES-256-GCM
 * (nonce = préfixe | n° du bloc ; données associées = `ENTPHOT1` | n° | dernier). Bloc par bloc : une
 * vidéo de plusieurs Go ne passe jamais entière en mémoire.
 */
object PhotoCrypto {
    val MAGIC = "ENTPHOT1".toByteArray()
    const val HEADER = 40
    const val CHUNK = 1 shl 20
    const val ITERATIONS = 210_000
    private const val TAG = 16

    /** Clé tirée du mot de passe (calcul volontairement lent : fait une fois, puis gardée). */
    class Key(val salt: ByteArray, val iterations: Int, val bytes: ByteArray)

    fun derive(password: String, salt: ByteArray = ByteArray(16).also { SecureRandom().nextBytes(it) }, iterations: Int = ITERATIONS): Key {
        val spec = PBEKeySpec(password.toCharArray(), salt, iterations, 256)
        val bytes = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).encoded
        spec.clearPassword()
        return Key(salt, iterations, bytes)
    }

    /** Taille du fichier chiffré (connue d'avance : l'ordinateur la vérifie). */
    fun encryptedSize(plain: Long, chunk: Int = CHUNK): Long = HEADER + plain + (plain / chunk + 1) * TAG

    fun newPrefix(): ByteArray = ByteArray(8).also { SecureRandom().nextBytes(it) }

    private fun aad(i: Int, last: Boolean) = ByteBuffer.allocate(13).put(MAGIC).putInt(i).put(if (last) 1 else 0).array()
    private fun nonce(prefix: ByteArray, i: Int) = ByteBuffer.allocate(12).put(prefix).putInt(i).array()

    /**
     * Chiffre [input] (de longueur [length]) vers [out]. Avec le même [prefix], le résultat est identique
     * octet pour octet : on peut le calculer une fois pour l'empreinte, puis une seconde fois pour l'envoi.
     */
    fun encrypt(input: InputStream, length: Long, out: OutputStream, key: Key, prefix: ByteArray, chunk: Int = CHUNK) {
        out.write(ByteBuffer.allocate(HEADER).put(MAGIC).putInt(key.iterations).put(key.salt).putInt(chunk).put(prefix).array())
        val k = SecretKeySpec(key.bytes, "AES")
        val count = length / chunk + 1
        val buf = ByteArray(chunk)
        for (i in 0 until count) {
            val want = if (i == count - 1) (length - i * chunk).toInt() else chunk
            var n = 0
            while (n < want) {
                val r = input.read(buf, n, want - n)
                if (r < 0) throw java.io.IOException("fichier modifié pendant l'envoi")
                n += r
            }
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.ENCRYPT_MODE, k, GCMParameterSpec(128, nonce(prefix, i.toInt())))
            c.updateAAD(aad(i.toInt(), i == count - 1))
            out.write(c.doFinal(buf, 0, n))
        }
    }

    /** Déchiffre (tests, et vérification du mot de passe). */
    fun decrypt(data: ByteArray, password: String): ByteArray {
        require(data.size >= HEADER && data.copyOfRange(0, 8).contentEquals(MAGIC)) { "pas une photo chiffrée" }
        val b = ByteBuffer.wrap(data)
        b.position(8)
        val iterations = b.int
        val salt = ByteArray(16).also { a -> b.get(a) }
        val chunk = b.int
        val prefix = ByteArray(8).also { a -> b.get(a) }
        val k = SecretKeySpec(derive(password, salt, iterations).bytes, "AES")
        val out = java.io.ByteArrayOutputStream()
        var pos = HEADER
        var i = 0
        while (true) {
            val n = minOf(chunk + TAG, data.size - pos)
            val last = pos + n == data.size
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, nonce(prefix, i)))
            c.updateAAD(aad(i, last))
            out.write(c.doFinal(data, pos, n))
            pos += n; i++
            if (last) return out.toByteArray()
        }
    }
}
