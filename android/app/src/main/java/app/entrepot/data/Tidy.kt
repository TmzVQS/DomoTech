package app.entrepot.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import java.time.LocalDate
import java.time.temporal.IsoFields
import java.util.Locale

/**
 * Range les sauvegardes égarées dans les dossiers choisis : une sauvegarde Moni-vie posée dans le
 * dossier MeloDyx va dans celui de Moni-vie, une sauvegarde à la racine ou dans un autre sous-dossier
 * va dans `année / mois / semaine` (comme les applis et l'Entrepôt de l'ordinateur). Seulement dans
 * les dossiers où Entrepôt a le droit d'écrire ; les fichiers ne sont jamais modifiés, seulement déplacés.
 */
object Tidy {
    private class Tree(val context: Context, val uri: Uri) {
        val r = context.contentResolver
        val rootId: String = DocumentsContract.getTreeDocumentId(uri)
        fun doc(id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(uri, id)

        data class Child(val name: String, val id: String, val dir: Boolean, val mime: String?)

        fun children(id: String): List<Child>? {
            val cols = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE)
            return r.query(DocumentsContract.buildChildDocumentsUriUsingTree(uri, id), cols, null, null, null)?.use { c ->
                val out = ArrayList<Child>()
                while (c.moveToNext()) {
                    val mime = c.getString(2)
                    out += Child(c.getString(1) ?: continue, c.getString(0), mime == DocumentsContract.Document.MIME_TYPE_DIR, mime)
                }
                out
            }
        }

        /** Fichiers (nom, identifiant, dossier parent, type) jusqu'à 4 niveaux. */
        fun files(): List<Triple<Child, String, Unit>> {
            val out = ArrayList<Triple<Child, String, Unit>>()
            fun walk(id: String, depth: Int) {
                for (c in children(id) ?: return) if (c.dir) { if (depth < 4 && !c.name.startsWith(".")) walk(c.id, depth + 1) } else out += Triple(c, id, Unit)
            }
            walk(rootId, 0)
            return out
        }

        /** Dossier « année / mois / semaine » d'un jour (créé au besoin). */
        fun dirFor(d: LocalDate): String {
            var id = rootId
            for (name in path(d)) {
                id = children(id)?.firstOrNull { it.dir && it.name == name }?.id
                    ?: DocumentsContract.createDocument(r, doc(id), DocumentsContract.Document.MIME_TYPE_DIR, name)?.let { DocumentsContract.getDocumentId(it) }
                    ?: error("dossier « $name » impossible à créer")
            }
            return id
        }
    }

    private val MONTHS = listOf("Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre")
    private val SHORT = listOf("janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")

    /** « 2026 », « 12 - Décembre », « Semaine 49 (30 nov. - 6 déc.) » : les mêmes noms partout. */
    fun path(d: LocalDate): List<String> {
        val monday = d.minusDays((d.dayOfWeek.value - 1).toLong())
        val sunday = monday.plusDays(6)
        val week = String.format(Locale.ROOT, "Semaine %02d (%d %s - %d %s)", d.get(IsoFields.WEEK_OF_WEEK_BASED_YEAR), monday.dayOfMonth, SHORT[monday.monthValue - 1],
            sunday.dayOfMonth, SHORT[sunday.monthValue - 1])
        return listOf(String.format(Locale.ROOT, "%04d", d.year), String.format(Locale.ROOT, "%02d - %s", d.monthValue, MONTHS[d.monthValue - 1]), week)
    }

    /**
     * Écrit une sauvegarde (renvoyée par l'ordinateur) dans le dossier choisi, rangée dans la semaine de sa date.
     * Faux si le dossier n'est pas modifiable.
     */
    fun place(context: Context, folder: Uri, name: String, data: ByteArray): Boolean = runCatching {
        val t = Tree(context, folder)
        val dir = t.dirFor(dateIn(name) ?: LocalDate.now())
        val mime = if (name.endsWith(".json", true)) "application/json" else "application/octet-stream"
        val dest = DocumentsContract.createDocument(t.r, t.doc(dir), mime, name) ?: return false
        t.r.openOutputStream(dest, "w")!!.use { it.write(data) }
        true
    }.getOrDefault(false)

    private val DATE = Regex("""\d{4}-\d{2}-\d{2}""")

    fun dateIn(name: String): LocalDate? = DATE.find(name)?.value?.let { runCatching { LocalDate.parse(it) }.getOrNull() }

    /** Range ce qui peut l'être ; renvoie le nombre de fichiers déplacés. */
    fun run(context: Context, store: Store): Int {
        var moved = 0
        val trees = Source.entries.filter { store.canTidy(it) }.associateWith { Tree(context, store.folder(it)!!) }
        for ((s, tree) in trees) {
            for ((f, parentId, _) in tree.files()) {
                val owner = Source.entries.firstOrNull { it.accepts(f.name) } ?: continue
                val day = dateIn(f.name) ?: continue
                // Le dossier de l'appli à qui appartient ce fichier (si c'est le même dossier : on range sur place)
                val target = when {
                    owner == s -> tree
                    trees[owner] != null && trees[owner]!!.uri != tree.uri -> trees[owner]!!
                    store.folder(owner) == tree.uri -> tree
                    else -> continue
                }
                val dir = runCatching { target.dirFor(day) }.getOrNull() ?: continue
                if (target === tree && parentId == dir) continue
                if (target.children(dir)?.any { it.name == f.name } == true) continue // déjà là : on n'écrase rien
                val ok = if (target.uri == tree.uri) {
                    runCatching { DocumentsContract.moveDocument(tree.r, tree.doc(f.id), tree.doc(parentId), tree.doc(dir)) != null }.getOrDefault(false)
                } else copyThenDelete(tree, f, target, dir)
                if (ok) moved++
            }
        }
        return moved
    }

    /** D'un dossier choisi à un autre (deux autorisations différentes) : copie, vérifie la taille, puis efface l'original. */
    private fun copyThenDelete(from: Tree, f: Tree.Child, to: Tree, dirId: String): Boolean = runCatching {
        val dest = DocumentsContract.createDocument(to.r, to.doc(dirId), f.mime ?: "application/octet-stream", f.name) ?: return false
        var n = 0L
        from.r.openInputStream(from.doc(f.id))!!.use { input -> to.r.openOutputStream(dest, "w")!!.use { out -> n = input.copyTo(out) } }
        val size = from.r.query(from.doc(f.id), arrayOf(DocumentsContract.Document.COLUMN_SIZE), null, null, null)?.use { c -> if (c.moveToFirst()) c.getLong(0) else -1 } ?: -1
        if (size >= 0 && size != n) { DocumentsContract.deleteDocument(to.r, dest); return false }
        DocumentsContract.deleteDocument(from.r, from.doc(f.id))
    }.getOrDefault(false)
}
