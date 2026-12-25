package app.entrepot.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

/** Ce que l'appli garde : ordinateurs jumelés, dossiers, journal des envois, événements. */
class Store(private val context: Context) {
    private val sp = context.getSharedPreferences("entrepot", Context.MODE_PRIVATE)

    private val _revision = MutableStateFlow(0)
    /** Change à chaque modification (les écrans relisent). */
    val revision: StateFlow<Int> = _revision.asStateFlow()
    fun changed() { _revision.value++ }

    init { migrateSingleComputer() }

    private val _computers = MutableStateFlow(readComputers())
    /** Ordinateurs jumelés (2 Mac, un PC sous Windows et Linux… chaque installation compte pour un). */
    val computers: StateFlow<List<Computer>> = _computers.asStateFlow()
    /** Le premier ordinateur jumelé (null s'il n'y en a aucun). */
    private val _computer = MutableStateFlow(_computers.value.firstOrNull())
    val computer: StateFlow<Computer?> = _computer.asStateFlow()

    private fun readComputers(): List<Computer> = runCatching {
        val a = JSONArray(sp.getString("ordis", "[]"))
        (0 until a.length()).mapNotNull { runCatching { Computer.fromJson(a.getJSONObject(it)) }.getOrNull() }
    }.getOrDefault(emptyList())

    private fun writeComputers(list: List<Computer>) {
        sp.edit().putString("ordis", JSONArray(list.map { it.toJson() }).toString()).apply()
        _computers.value = list
        _computer.value = list.firstOrNull()
        changed()
    }

    /** Versions 1.0.x : un seul ordinateur (« ordi ») et son journal d'envois. */
    private fun migrateSingleComputer() {
        val old = sp.getString("ordi", null) ?: return
        val c = runCatching { Computer.fromJson(JSONObject(old)) }.getOrNull()
        val e = sp.edit().remove("ordi")
        if (c != null && !sp.contains("ordis")) {
            val fp = c.fingerprint
            e.putString("ordis", JSONArray(listOf(c.toJson())).toString())
            e.putStringSet("envoyes_$fp", sp.getStringSet("envoyes", emptySet()).orEmpty())
            sp.getString("ip", null)?.let { e.putString("ip_$fp", it) }
            e.putLong("contact_$fp", sp.getLong("contact", 0))
            sp.getString("reveil", null)?.let { e.putString("reveil_$fp", it) }
        }
        e.remove("envoyes").remove("ip").remove("contact").remove("reveil").apply()
    }

    fun byFingerprint(fp: String): Computer? = _computers.value.firstOrNull { it.fingerprint == fp }

    /** Ajoute un ordinateur, ou le met à jour s'il est déjà jumelé (même empreinte : rejumelage). */
    fun addComputer(c: Computer) {
        // Le QR code qu'on vient de lire donne le bon port
        sp.edit().remove("port_${c.fingerprint}").apply()
        val list = _computers.value
        val i = list.indexOfFirst { it.fingerprint == c.fingerprint }
        if (i < 0) {
            // Nouvel ordinateur : tout est à lui envoyer (il dira lui-même ce qu'il a déjà)
            sp.edit().remove("envoyes_${c.fingerprint}").apply()
            writeComputers(list + c)
        } else {
            // Rejumelage : le nom choisi sur le téléphone est gardé
            val keep = if (sp.getBoolean("nom_perso_${c.fingerprint}", false)) c.copy(name = list[i].name) else c
            writeComputers(list.toMutableList().also { it[i] = keep })
        }
    }

    /** Renomme un ordinateur sur le téléphone (le nom reste même après un rejumelage). */
    fun renameComputer(fp: String, name: String) {
        val n = name.trim().ifEmpty { return }
        sp.edit().putBoolean("nom_perso_$fp", true).apply()
        writeComputers(_computers.value.map { if (it.fingerprint == fp) it.copy(name = n) else it })
    }

    fun removeComputer(fp: String) {
        sp.edit().remove("envoyes_$fp").remove("ip_$fp").remove("port_$fp").remove("contact_$fp").remove("reveil_$fp").remove("auto_$fp").remove("nom_perso_$fp").apply()
        PhotoLibrary.forget(context, fp)
        writeComputers(_computers.value.filter { it.fingerprint != fp })
    }

    /** Adresse IP trouvée par Bonjour (l'IP du QR code peut changer). */
    fun lastIp(fp: String): String? = sp.getString("ip_$fp", null)
    fun setLastIp(fp: String, ip: String?) = sp.edit().putString("ip_$fp", ip).apply()

    /** Port annoncé par Bonjour (celui du QR code peut changer) ; null : celui du jumelage. */
    fun lastPort(fp: String): Int? = sp.getInt("port_$fp", 0).takeIf { it in 1..65535 }
    fun setLastPort(fp: String, port: Int) = sp.edit().putInt("port_$fp", port).apply()

    /** Dernière réponse de cet ordinateur. */
    fun lastContact(fp: String): Long = sp.getLong("contact_$fp", 0)
    fun setLastContact(fp: String, t: Long) { sp.edit().putLong("contact_$fp", t).apply() } // sans changed() : l'état affiché suffit, et les dossiers seraient relus à chaque vérification
    /** Dernière réponse de n'importe quel ordinateur. */
    val lastContactAny: Long get() = _computers.value.maxOfOrNull { lastContact(it.fingerprint) } ?: 0

    /** Heure du réveil quotidien programmé sur cet ordinateur (« 03:00 »), s'il y en a un. */
    fun wake(fp: String): String? = sp.getString("reveil_$fp", null)
    fun setWake(fp: String, v: String?) { if (v != wake(fp)) { sp.edit().putString("reveil_$fp", v).apply(); changed() } }

    /** Cet ordinateur reçoit-il les envois automatiques ? (sinon : seulement à la main) */
    fun auto(fp: String): Boolean = sp.getBoolean("auto_$fp", true)
    fun setAuto(fp: String, v: Boolean) { sp.edit().putBoolean("auto_$fp", v).apply(); changed() }

    /** Ordinateurs qui reçoivent les envois automatiques. */
    fun autoComputers(): List<Computer> = _computers.value.filter { auto(it.fingerprint) }

    // ------------------------------------------------------------ quand envoyer

    var schedule: Schedule
        get() = Schedule(Schedule.Mode.byId(sp.getString("envoi_mode", null)), sp.getInt("envoi_toutes", 3), sp.getInt("envoi_heure", 20))
        set(v) { sp.edit().putString("envoi_mode", v.mode.id).putInt("envoi_toutes", v.everyHours).putInt("envoi_heure", v.fromHour).apply(); changed() }

    /** Dernier passage automatique qui a joint un ordinateur (pour « toutes les X h », « une fois par jour »). */
    var lastAutoRun: Long
        get() = sp.getLong("envoi_dernier_auto", 0)
        set(v) = sp.edit().putLong("envoi_dernier_auto", v).apply()

    private val _theme = MutableStateFlow(sp.getString("apparence", null) ?: "systeme")
    /** Apparence choisie : « systeme », « clair » ou « sombre ». */
    val theme: StateFlow<String> = _theme.asStateFlow()
    fun setTheme(v: String) { sp.edit().putString("apparence", v).apply(); _theme.value = v }

    var onboarded: Boolean
        get() = sp.getBoolean("accueil", false)
        set(v) { sp.edit().putBoolean("accueil", v).apply(); changed() }

    /** Dessin choisi pour un graphique des statistiques (par titre), ou null. */
    fun chartKind(title: String): String? = sp.getString("graphe_$title", null)

    fun setChartKind(title: String, kind: String) = sp.edit().putString("graphe_$title", kind).apply()

    /** Photos et vidéos envoyées (chiffrées) aux ordinateurs. */
    var photosOn: Boolean
        get() = sp.getBoolean("photos", false)
        set(v) { sp.edit().putBoolean("photos", v).apply(); changed() }

    /** Photos envoyées dès qu'elles sont prises (sur le Wi-Fi), sans attendre le réglage « quand envoyer ». */
    var photosInstant: Boolean
        get() = sp.getBoolean("photos_tout_de_suite", true)
        set(v) { sp.edit().putBoolean("photos_tout_de_suite", v).apply(); changed() }

    /** NutriFood : compter les journées incomplètes dans les moyennes (non par défaut). */
    var keepPartial: Boolean
        get() = sp.getBoolean("journees_incompletes", false)
        set(v) = sp.edit().putBoolean("journees_incompletes", v).apply()

    // ------------------------------------------------------------ dossiers

    fun folder(s: Source): Uri? = sp.getString("dossier_${s.id}", null)?.let(Uri::parse)

    fun setFolder(s: Source, uri: Uri?) {
        val old = folder(s)
        val rw = android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        // L'ancien dossier est rendu, sauf si une autre appli l'utilise encore
        if (old != null && old != uri && Source.entries.none { it != s && folder(it) == old }) runCatching {
            context.contentResolver.releasePersistableUriPermission(old, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
            context.contentResolver.releasePersistableUriPermission(old, android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        // Lecture et écriture : l'écriture sert seulement à ranger les sauvegardes égarées (jamais à les modifier)
        if (uri != null) runCatching { context.contentResolver.takePersistableUriPermission(uri, rw) }
            .onFailure { context.contentResolver.takePersistableUriPermission(uri, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        sp.edit().putString("dossier_${s.id}", uri?.toString()).apply()
        changed()
    }

    /** Entrepôt peut-il ranger les fichiers de ce dossier ? (dossiers choisis avant la 1.0.6 : lecture seule) */
    fun canTidy(s: Source): Boolean {
        val f = folder(s) ?: return false
        return context.contentResolver.persistedUriPermissions.any { it.uri == f && it.isWritePermission }
    }

    /** Nom lisible d'un dossier choisi (« Documents/Sauvegardes »). */
    fun folderLabel(uri: Uri): String = runCatching { DocumentsContract.getTreeDocumentId(uri).substringAfter(':').ifBlank { "Stockage principal" } }.getOrDefault("Dossier choisi")

    /**
     * Les sauvegardes d'une appli présentes dans son dossier, y compris dans les sous-dossiers
     * (rangement par année / mois / semaine). Null si le dossier n'est plus accessible.
     */
    fun files(s: Source): List<LocalFile>? {
        val tree = folder(s) ?: return emptyList()
        return runCatching {
            val cols = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED, DocumentsContract.Document.COLUMN_MIME_TYPE)
            val out = ArrayList<LocalFile>()
            fun walk(docId: String, depth: Int): Boolean {
                val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, docId)
                val c = context.contentResolver.query(children, cols, null, null, null) ?: return false
                c.use {
                    while (it.moveToNext()) {
                        val name = it.getString(1) ?: continue
                        if (it.getString(4) == DocumentsContract.Document.MIME_TYPE_DIR) {
                            // Année / mois / semaine : 3 niveaux suffisent, on s'arrête à 4
                            if (depth < 4 && !name.startsWith(".")) walk(it.getString(0), depth + 1)
                            continue
                        }
                        if (!s.accepts(name)) continue
                        out += LocalFile(s, name, it.getLong(2), it.getLong(3), DocumentsContract.buildDocumentUriUsingTree(tree, it.getString(0)).toString())
                    }
                }
                return true
            }
            if (!walk(DocumentsContract.getTreeDocumentId(tree), 0)) return null
            out
        }.getOrNull()
    }

    // ------------------------------------------------------------ journal des envois

    /** Fichiers déjà envoyés à cet ordinateur (clés de [LocalFile.key]). */
    fun sent(fp: String): Set<String> = sp.getStringSet("envoyes_$fp", emptySet()).orEmpty()

    @Synchronized
    fun markSent(fp: String, keys: Collection<String>) {
        if (keys.isEmpty()) return
        // On ne garde que les 500 dernières clés (le téléphone n'en garde de toute façon que quelques-unes par appli)
        val all = (sent(fp) + keys).toList().takeLast(500).toSet()
        sp.edit().putStringSet("envoyes_$fp", all).apply()
        changed()
    }

    /** Ce fichier est-il arrivé sur tous les ordinateurs qui reçoivent les envois automatiques ? */
    fun sentEverywhere(key: String): Boolean {
        val targets = autoComputers().ifEmpty { _computers.value }
        return targets.isNotEmpty() && targets.all { key in sent(it.fingerprint) }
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
