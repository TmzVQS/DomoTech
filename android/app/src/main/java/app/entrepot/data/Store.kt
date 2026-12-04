package app.entrepot.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

/** Ce que l'appli garde : ordinateur jumelé, dossiers, journal des envois, événements. */
class Store(private val context: Context) {
    private val sp = context.getSharedPreferences("entrepot", Context.MODE_PRIVATE)

    private val _computer = MutableStateFlow(readComputer())
    val computer: StateFlow<Computer?> = _computer.asStateFlow()

    private val _revision = MutableStateFlow(0)
    /** Change à chaque modification (les écrans relisent). */
    val revision: StateFlow<Int> = _revision.asStateFlow()
    private fun changed() { _revision.value++ }

    private fun readComputer(): Computer? = sp.getString("ordi", null)?.let { runCatching { Computer.fromJson(JSONObject(it)) }.getOrNull() }

    fun setComputer(c: Computer?) {
        sp.edit().apply { if (c == null) remove("ordi") else putString("ordi", c.toJson().toString()) }.apply()
        _computer.value = c
        // Nouvel ordinateur : tout est à renvoyer (il dira lui-même ce qu'il a déjà)
        if (c != null) sp.edit().remove("envoyes").apply()
        changed()
    }

    /** Adresse IP trouvée par Bonjour (l'IP du QR code peut changer). */
    var lastIp: String?
        get() = sp.getString("ip", null)
        set(v) { sp.edit().putString("ip", v).apply() }

    var lastContact: Long
        get() = sp.getLong("contact", 0)
        set(v) { sp.edit().putLong("contact", v).apply(); changed() }

    /** Heure du réveil quotidien programmé sur l'ordinateur (« 03:00 »), s'il y en a un. */
    var wake: String?
        get() = sp.getString("reveil", null)
        set(v) { if (v != wake) { sp.edit().putString("reveil", v).apply(); changed() } }

    var onboarded: Boolean
        get() = sp.getBoolean("accueil", false)
        set(v) { sp.edit().putBoolean("accueil", v).apply(); changed() }

    /** Dessin choisi pour un graphique des statistiques (par titre), ou null. */
    fun chartKind(title: String): String? = sp.getString("graphe_$title", null)

    fun setChartKind(title: String, kind: String) = sp.edit().putString("graphe_$title", kind).apply()

    // ------------------------------------------------------------ dossiers

    fun folder(s: Source): Uri? = sp.getString("dossier_${s.id}", null)?.let(Uri::parse)

    fun setFolder(s: Source, uri: Uri?) {
        val old = folder(s)
        if (old != null && old != uri) runCatching {
            context.contentResolver.releasePersistableUriPermission(old, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        if (uri != null) context.contentResolver.takePersistableUriPermission(uri, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
        sp.edit().putString("dossier_${s.id}", uri?.toString()).apply()
        changed()
    }

    /** Nom lisible d'un dossier choisi (« Documents/Sauvegardes »). */
    fun folderLabel(uri: Uri): String = runCatching { DocumentsContract.getTreeDocumentId(uri).substringAfter(':').ifBlank { "Stockage principal" } }.getOrDefault("Dossier choisi")

    /** Les sauvegardes d'une appli présentes dans son dossier. Null si le dossier n'est plus accessible. */
    fun files(s: Source): List<LocalFile>? {
        val tree = folder(s) ?: return emptyList()
        return runCatching {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            val cols = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED, DocumentsContract.Document.COLUMN_MIME_TYPE)
            val out = ArrayList<LocalFile>()
            context.contentResolver.query(children, cols, null, null, null)?.use { c ->
                while (c.moveToNext()) {
                    val name = c.getString(1) ?: continue
                    if (c.getString(4) == DocumentsContract.Document.MIME_TYPE_DIR || !s.accepts(name)) continue
                    out += LocalFile(s, name, c.getLong(2), c.getLong(3), DocumentsContract.buildDocumentUriUsingTree(tree, c.getString(0)).toString())
                }
            } ?: return null
            out
        }.getOrNull()
    }

    // ------------------------------------------------------------ journal des envois

    fun sent(): Set<String> = sp.getStringSet("envoyes", emptySet()).orEmpty()

    fun markSent(keys: Collection<String>) {
        if (keys.isEmpty()) return
        // On ne garde que les 500 dernières clés (le téléphone n'en garde de toute façon que quelques-unes par appli)
        val all = (sent() + keys).toList().takeLast(500).toSet()
        sp.edit().putStringSet("envoyes", all).apply()
        changed()
    }

    /** Dernier envoi réussi par appli : quand, et quel fichier. */
    fun lastSent(s: Source): Pair<Long, String>? {
        val t = sp.getLong("envoi_t_${s.id}", 0)
        return if (t == 0L) null else t to sp.getString("envoi_n_${s.id}", "").orEmpty()
    }

    fun setLastSent(s: Source, name: String) {
        sp.edit().putLong("envoi_t_${s.id}", System.currentTimeMillis()).putString("envoi_n_${s.id}", name).apply()
        changed()
    }

    // ------------------------------------------------------------ journal des événements

    data class Event(val time: Long, val text: String, val error: Boolean)

    fun events(): List<Event> = runCatching {
        val a = JSONArray(sp.getString("journal", "[]"))
        (0 until a.length()).map { a.getJSONObject(it).let { o -> Event(o.getLong("t"), o.getString("m"), o.optBoolean("e")) } }
    }.getOrDefault(emptyList())

    @Synchronized
    fun log(text: String, error: Boolean = false) {
        val list = listOf(Event(System.currentTimeMillis(), text, error)) + events().take(49)
        sp.edit().putString("journal", JSONArray(list.map { JSONObject().put("t", it.time).put("m", it.text).put("e", it.error) }).toString()).apply()
        changed()
    }
}
