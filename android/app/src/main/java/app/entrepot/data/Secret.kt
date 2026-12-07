package app.entrepot.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Mot de passe des sauvegardes Moni-vie, retenu sur le téléphone : chiffré par une clé du Keystore
 * d'Android (qui ne quitte jamais le téléphone), jamais en clair dans les réglages.
 */
class Secret(context: Context) {
    private val sp = context.getSharedPreferences("secret", Context.MODE_PRIVATE)
    private val alias = "entrepot-monivie"

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(alias, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return gen.generateKey()
    }

    var moniviePassword: String?
        get() = runCatching {
            val blob = Base64.decode(sp.getString("mdp", null) ?: return null, Base64.NO_WRAP)
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, blob.copyOfRange(0, 12)))
            String(c.doFinal(blob, 12, blob.size - 12))
        }.getOrNull()
        set(v) {
            if (v == null) { sp.edit().remove("mdp").apply(); return }
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.ENCRYPT_MODE, key())
            sp.edit().putString("mdp", Base64.encodeToString(c.iv + c.doFinal(v.toByteArray()), Base64.NO_WRAP)).apply()
        }

    private fun seal(v: ByteArray): String {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, key())
        return Base64.encodeToString(c.iv + c.doFinal(v), Base64.NO_WRAP)
    }

    private fun open(s: String): ByteArray {
        val blob = Base64.decode(s, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, blob.copyOfRange(0, 12)))
        return c.doFinal(blob, 12, blob.size - 12)
    }

    /**
     * Clé des photos, tirée du mot de passe choisi (le mot de passe lui-même n'est pas gardé). Chiffrée
     * par la clé du Keystore, comme le mot de passe Moni-vie.
     */
    var photoKey: PhotoCrypto.Key?
        get() = runCatching {
            val b = java.nio.ByteBuffer.wrap(open(sp.getString("photos", null) ?: return null))
            val salt = ByteArray(16).also { a -> b.get(a) }
            val it = b.int
            PhotoCrypto.Key(salt, it, ByteArray(32).also { a -> b.get(a) })
        }.getOrNull()
        set(v) {
            if (v == null) { sp.edit().remove("photos").apply(); return }
            sp.edit().putString("photos", seal(java.nio.ByteBuffer.allocate(52).put(v.salt).putInt(v.iterations).put(v.bytes).array())).apply()
        }
}
