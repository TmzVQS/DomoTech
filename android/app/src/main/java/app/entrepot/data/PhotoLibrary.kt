package app.entrepot.data

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/** Une photo ou une vidéo de la galerie du téléphone. */
data class Photo(val id: Long, val name: String, val size: Long, val modified: Long, val taken: Long, val video: Boolean) {
    /** Change si la photo est modifiée (recadrée…) : elle sera renvoyée. */
    val key get() = "$id:$size:$modified"
    val uri: Uri get() = ContentUris.withAppendedId(if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)
    val day: LocalDate get() = Instant.ofEpochMilli(if (taken > 0) taken else modified * 1000).atZone(ZoneId.systemDefault()).toLocalDate()
}

/** Lecture de la galerie (MediaStore) et suivi de ce qui a été envoyé à chaque ordinateur. */
object PhotoLibrary {
    /** Autorisations à demander pour lire les photos et vidéos (et garder leur lieu de prise de vue). */
    fun permissions(): Array<String> = if (Build.VERSION.SDK_INT >= 33)
        arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.ACCESS_MEDIA_LOCATION)
    else arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.ACCESS_MEDIA_LOCATION)

    private fun granted(context: Context, p: String) = ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED

    /** Accès complet à la galerie. */
    fun canRead(context: Context): Boolean = if (Build.VERSION.SDK_INT >= 33)
        granted(context, Manifest.permission.READ_MEDIA_IMAGES) && granted(context, Manifest.permission.READ_MEDIA_VIDEO)
    else granted(context, Manifest.permission.READ_EXTERNAL_STORAGE)

    /** Android 14 : seulement quelques photos choisies (pas toute la galerie). */
    fun partial(context: Context): Boolean = Build.VERSION.SDK_INT >= 34 && !canRead(context) &&
        granted(context, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)

    /** Toutes les photos et vidéos (les plus récentes d'abord). Vide sans autorisation. */
    fun list(context: Context): List<Photo> {
        if (!canRead(context) && !partial(context)) return emptyList()
        val out = ArrayList<Photo>()
        for (video in listOf(false, true)) {
            val coll = if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
            val cols = arrayOf(MediaStore.MediaColumns._ID, MediaStore.MediaColumns.DISPLAY_NAME, MediaStore.MediaColumns.SIZE,
                MediaStore.MediaColumns.DATE_MODIFIED, MediaStore.MediaColumns.DATE_TAKEN)
            runCatching {
                context.contentResolver.query(coll, cols, "${MediaStore.MediaColumns.SIZE} > 0", null, null)?.use { c ->
                    while (c.moveToNext()) {
                        val name = c.getString(1) ?: continue
                        out += Photo(c.getLong(0), name, c.getLong(2), c.getLong(3), c.getLong(4), video)
                    }
                }
            }
        }
        return out.sortedByDescending { if (it.taken > 0) it.taken else it.modified * 1000 }
    }

    /**
     * Nom sous lequel la photo est envoyée : son nom, sauf si une autre photo porte le même (deux
     * « image.jpg » de deux applis) ; on ajoute alors son numéro, toujours le même.
     */
    fun uploadNames(photos: List<Photo>): Map<Long, String> {
        val count = photos.groupingBy { it.name.lowercase() }.eachCount()
        return photos.associate { p ->
            p.id to if ((count[p.name.lowercase()] ?: 0) <= 1) p.name else {
                val dot = p.name.lastIndexOf('.')
                if (dot > 0) "${p.name.substring(0, dot)} (${p.id})${p.name.substring(dot)}" else "${p.name} (${p.id})"
            }
        }
    }

    /** Pour lire la photo avec son lieu de prise de vue (sinon Android l'efface des données de la photo). */
    fun openUri(context: Context, p: Photo): Uri =
        if (granted(context, Manifest.permission.ACCESS_MEDIA_LOCATION) && !p.video) runCatching { MediaStore.setRequireOriginal(p.uri) }.getOrDefault(p.uri) else p.uri

    private fun sentFile(context: Context, fp: String) = File(context.filesDir, "photos-envoyees-${fp.take(16)}.txt")

    /** Photos déjà envoyées à un ordinateur (clés). */
    fun sent(context: Context, fp: String): MutableSet<String> =
        runCatching { sentFile(context, fp).readLines().filter { it.isNotBlank() }.toHashSet() }.getOrDefault(HashSet())

    @Synchronized
    fun markSent(context: Context, fp: String, keys: Collection<String>) {
        if (keys.isEmpty()) return
        runCatching { sentFile(context, fp).appendText(keys.joinToString("\n", postfix = "\n")) }
    }

    fun forget(context: Context, fp: String) { sentFile(context, fp).delete(); chosenFile(context, fp).delete() }

    /** Ne plus compter ces photos comme envoyées à [fp] : elles repartiront au prochain envoi. */
    @Synchronized
    fun unmark(context: Context, fp: String, keys: Set<String>) {
        if (keys.isEmpty()) return
        val keep = sent(context, fp) - keys
        runCatching { sentFile(context, fp).writeText(if (keep.isEmpty()) "" else keep.joinToString("\n", postfix = "\n")) }
    }

    private fun chosenFile(context: Context, fp: String) = File(context.filesDir, "photos-choisies-${fp.take(16)}.txt")

    /** Photos choisies dans l'onglet Photos pour partir (ou repartir) vers [fp], même si l'envoi automatique est coupé. */
    fun chosen(context: Context, fp: String): Set<String> =
        runCatching { chosenFile(context, fp).readLines().filter { it.isNotBlank() }.toHashSet() }.getOrDefault(HashSet())

    @Synchronized
    fun choose(context: Context, fp: String, keys: Collection<String>) {
        if (keys.isEmpty()) return
        val all = chosen(context, fp) + keys
        runCatching { chosenFile(context, fp).writeText(all.joinToString("\n", postfix = "\n")) }
    }

    /** Ne plus envoyer ces photos choisies (envoyées, ou disparues de la galerie). */
    @Synchronized
    fun unchoose(context: Context, fp: String, keys: Set<String>) {
        if (keys.isEmpty()) return
        val keep = chosen(context, fp) - keys
        runCatching { chosenFile(context, fp).writeText(if (keep.isEmpty()) "" else keep.joinToString("\n", postfix = "\n")) }
    }

    private fun recheckFile(context: Context, fp: String) = File(context.filesDir, "photos-a-verifier-${fp.take(16)}")

    /**
     * Au prochain envoi, demander à l'ordinateur quelles photos il a vraiment, et renvoyer celles qui
     * y manquent (effacées sur l'ordinateur, disque changé…).
     */
    fun requestRecheck(context: Context, fps: Collection<String>) = fps.forEach { runCatching { recheckFile(context, it).writeText("1") } }
    fun needsRecheck(context: Context, fp: String) = recheckFile(context, fp).exists()
    fun doneRecheck(context: Context, fp: String) { recheckFile(context, fp).delete() }
}
