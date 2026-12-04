package app.entrepot.work

import android.content.Context
import android.net.Uri
import app.entrepot.EntrepotApp
import app.entrepot.data.ComputerState
import app.entrepot.data.Errors
import app.entrepot.data.Plan
import app.entrepot.data.Source
import app.entrepot.net.Api
import app.entrepot.net.Discovery
import app.entrepot.net.Network
import app.entrepot.net.ServerError
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.IOException

/** Résultat d'un passage d'envoi. */
data class SyncResult(val sent: Int, val failed: Int, val reached: Boolean, val error: String? = null)

/** Envoi des nouvelles sauvegardes vers l'ordinateur jumelé. */
class Sync(private val context: Context) {
    private val app get() = context.applicationContext as EntrepotApp
    private val store get() = app.store
    private val lock = Mutex()

    private val _state = MutableStateFlow<ComputerState>(ComputerState.Unknown)
    /** État de l'ordinateur, mis à jour par les vérifications et les envois. */
    val state: StateFlow<ComputerState> = _state.asStateFlow()

    /** Y a-t-il quelque chose de nouveau à envoyer ? (sans réseau) */
    fun pending(): List<app.entrepot.data.LocalFile> = Source.entries.flatMap { s -> Plan.toSend(store.files(s).orEmpty(), store.sent(), null) }

    private fun api(): Api? = store.computer.value?.let { Api(context, it, store.lastIp) }

    /** Retrouve l'ordinateur par Bonjour (son IP a pu changer). True s'il est annoncé sur le réseau. */
    private suspend fun discover(): Boolean {
        val c = store.computer.value ?: return false
        val found = Discovery.find(context, c.fingerprint) ?: return false
        store.lastIp = found.ip
        return true
    }

    /** L'ordinateur se réveille chaque nuit : un envoi est prévu juste après son réveil. */
    private fun noteWake(wake: String?) {
        val changed = store.wake != wake
        store.wake = wake
        if (changed) SyncWorker.scheduleWake(context, wake)
    }

    /** Vérifie que l'ordinateur répond (écran d'accueil). */
    suspend fun check(): ComputerState {
        val api = api() ?: return ComputerState.Unknown.also { _state.value = it }
        if (lock.isLocked) return _state.value // un envoi est en cours : son état fait foi
        val s = when {
            !Network.onWifi(context) -> ComputerState.NoWifi
            else -> try {
                val st = api.status()
                api.workingIp?.let { if (it != store.computer.value?.host) store.lastIp = it }
                noteWake(st.wake)
                store.lastContact = System.currentTimeMillis()
                ComputerState.Online(st.freeBytes, st.version)
            } catch (e: ServerError) {
                ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401)
            } catch (e: IOException) {
                if (e.cause is java.security.cert.CertificateException || e is javax.net.ssl.SSLException)
                    ComputerState.Error("Un autre appareil répond à la place de l'ordinateur jumelé. Rejumelle si tu as réinstallé l'Entrepôt.", repair = true)
                else if (discover()) {
                    // Annoncé mais muet : il dort, ou l'IP vient de changer → un dernier essai
                    runCatching { api().let { it!!.status() } }.fold(
                        { store.lastContact = System.currentTimeMillis(); ComputerState.Online(it.freeBytes, it.version) },
                        { ComputerState.Asleep })
                } else ComputerState.Unreachable(store.lastContact.takeIf { it > 0 })
            }
        }
        _state.value = s
        return s
    }

    /**
     * Demande des statistiques à l'ordinateur (JSON brut). Retrouve son adresse par Bonjour si elle a changé.
     * Les erreurs ont un message en français clair.
     */
    suspend fun stats(source: String, period: String, date: String): String {
        val computer = store.computer.value ?: throw IOException("Aucun ordinateur jumelé.")
        if (!Network.onWifi(context)) throw IOException("Le téléphone n'est pas sur le Wi-Fi de la maison.")
        val unreachable = "L'ordinateur ne répond pas : il est peut-être éteint ou en veille."
        try {
            val api = Api(context, computer, store.lastIp)
            return api.stats(source, period, date).also {
                api.workingIp?.let { ip -> if (ip != computer.host) store.lastIp = ip }
                store.lastContact = System.currentTimeMillis()
            }
        } catch (e: ServerError) {
            // Ancienne version de l'Entrepôt sur l'ordinateur : pas encore de statistiques à donner
            if (e.code == 404 && e.message == Errors.forCode(404, null))
                throw IOException("Mets à jour l'Entrepôt sur l'ordinateur pour voir les statistiques ici.")
            throw e
        } catch (e: IOException) {
            if (e.cause is java.security.cert.CertificateException || e is javax.net.ssl.SSLException)
                throw IOException("Un autre appareil répond à la place de l'ordinateur jumelé. Rejumelle dans Réglages.")
            if (!discover()) throw IOException(unreachable)
            try {
                return Api(context, computer, store.lastIp).stats(source, period, date).also { store.lastContact = System.currentTimeMillis() }
            } catch (e2: ServerError) {
                throw e2
            } catch (e2: IOException) {
                throw IOException(unreachable)
            }
        }
    }

    /** Envoie tout ce qui est nouveau. Ne fait aucune connexion s'il n'y a rien à envoyer, sauf si [force]. */
    suspend fun run(force: Boolean = false): SyncResult = lock.withLock {
        val computer = store.computer.value ?: return SyncResult(0, 0, false, "Pas d'ordinateur jumelé")
        // Dossier devenu inaccessible (autorisation retirée, dossier supprimé)
        Source.entries.filter { store.folder(it) != null && store.files(it) == null }.forEach {
            store.log("${it.label} : le dossier n'est plus accessible, choisis-le à nouveau dans Réglages", error = true)
        }
        if (!force && pending().isEmpty()) return SyncResult(0, 0, false)
        if (!Network.onWifi(context)) return SyncResult(0, 0, false, "Pas sur le Wi-Fi").also { _state.value = ComputerState.NoWifi }
        var api = Api(context, computer, store.lastIp)
        try {
            api.status()
        } catch (e: ServerError) {
            store.log(e.message ?: "Erreur", error = true)
            _state.value = ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401)
            return SyncResult(0, 0, true, e.message)
        } catch (e: IOException) {
            if (!discover()) return SyncResult(0, 0, false, "Ordinateur injoignable").also { _state.value = ComputerState.Unreachable(store.lastContact.takeIf { it > 0 }) }
            api = Api(context, computer, store.lastIp)
            try { api.status() } catch (e2: IOException) {
                _state.value = ComputerState.Asleep
                return SyncResult(0, 0, false, "L'ordinateur dort")
            }
        }
        store.lastContact = System.currentTimeMillis()
        api.workingIp?.let { store.lastIp = it }
        runCatching { noteWake(api.status().wake) }

        var sent = 0; var failed = 0; var error: String? = null
        for (s in Source.entries) {
            val files = store.files(s) ?: continue
            val todo = Plan.toSend(files, store.sent(), null)
            if (todo.isEmpty()) continue
            // Ce que l'ordinateur a déjà (après une réinstallation du téléphone, par exemple)
            val remote = try { api.inventory(s.id) } catch (e: IOException) { null }
            store.markSent(Plan.alreadyThere(files, store.sent(), remote).map { it.key })
            val list = Plan.toSend(files, store.sent(), remote)
            list.forEachIndexed { i, f ->
                _state.value = ComputerState.Sending("${s.label} ${i + 1}/${list.size}")
                try {
                    val uri = Uri.parse(f.uri)
                    val open = { context.contentResolver.openInputStream(uri) ?: throw IOException("fichier illisible") }
                    val sha = Api.sha256(open)
                    val stored = api.upload(s.id, f.name, f.size, sha, open) { }
                    store.markSent(listOf(f.key))
                    store.setLastSent(s, f.name)
                    store.log("${s.label} : ${f.name} envoyé" + if (stored != f.name) " (gardé sous « $stored »)" else "")
                    sent++
                } catch (e: ServerError) {
                    failed++; error = e.message
                    store.log("${s.label} : ${f.name} refusé : ${e.message}", error = true)
                    if (e.code == 401 || e.code == 507) {
                        _state.value = ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401)
                        return SyncResult(sent, failed, true, error)
                    }
                } catch (e: IOException) {
                    failed++; error = "Envoi interrompu (${e.message})"
                    store.log("${s.label} : ${f.name} pas envoyé, nouvel essai plus tard", error = true)
                    _state.value = ComputerState.Unreachable(store.lastContact)
                    return SyncResult(sent, failed, true, error)
                }
            }
        }
        store.lastContact = System.currentTimeMillis()
        _state.value = runCatching { api.status() }.fold({ ComputerState.Online(it.freeBytes, it.version) }, { ComputerState.Online(null, null) })
        SyncResult(sent, failed, true, error)
    }
}
