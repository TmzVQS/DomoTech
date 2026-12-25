package app.entrepot.work

import android.content.Context
import android.net.Uri
import app.entrepot.EntrepotApp
import app.entrepot.data.Computer
import app.entrepot.data.ComputerState
import app.entrepot.data.Errors
import app.entrepot.data.LocalFile
import app.entrepot.data.Photo
import app.entrepot.data.PhotoCrypto
import app.entrepot.data.PhotoLibrary
import app.entrepot.data.Plan
import app.entrepot.data.Source
import app.entrepot.data.Tidy
import app.entrepot.net.Api
import app.entrepot.net.Discovery
import app.entrepot.net.Network
import app.entrepot.net.ServerError
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.IOException
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId

/** Résultat d'un passage d'envoi. */
data class SyncResult(val sent: Int, val failed: Int, val reached: Boolean, val error: String? = null)

/** Envoi des nouvelles sauvegardes vers les ordinateurs jumelés. */
/** Version de développement : parle à la version de développement de Calendrimoi. */
private val CALENDRIMOI = "app.calendrimoi" + if (app.entrepot.BuildConfig.DEBUG) ".debug" else ""
private const val CALENDRIMOI_ACTION = "app.calendrimoi.MODIFS_ORDINATEUR"

class Sync(private val context: Context) {
    private val app get() = context.applicationContext as EntrepotApp
    private val store get() = app.store
    private val lock = Mutex()

    private val _states = MutableStateFlow<Map<String, ComputerState>>(emptyMap())
    /** État de chaque ordinateur (par empreinte), mis à jour par les vérifications et les envois. */
    val states: StateFlow<Map<String, ComputerState>> = _states.asStateFlow()

    private fun setState(fp: String, s: ComputerState) { _states.update { it + (fp to s) } }

    /** Envoi demandé à la main : où il en est, et son résultat. */
    data class Manual(val sending: Boolean = false, val result: String? = null)
    private val _manual = MutableStateFlow(Manual())
    val manual: StateFlow<Manual> = _manual.asStateFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /**
     * Bouton « Envoyer maintenant » : à un ordinateur ([fp]) ou à tous (null). Continue si on change d'onglet
     * ou si on tourne le téléphone (l'envoi était coupé net quand l'écran disparaissait).
     */
    fun sendNow(fp: String?) {
        if (_manual.value.sending) return
        _manual.value = Manual(sending = true)
        scope.launch {
            val list = if (fp != null) listOf(fp) else store.computers.value.map { it.fingerprint }
            var sent = 0; var reached = false; var error: String? = null
            for (f in list) {
                val r = try { run(force = true, only = f) } catch (e: Exception) { SyncResult(0, 0, false, "Envoi interrompu (${e.message})") }
                sent += r.sent; reached = reached || r.reached
                if (r.error != null) error = if (list.size > 1) "${store.byFingerprint(f)?.name} : ${r.error}" else r.error
            }
            _manual.value = Manual(false, when {
                sent > 0 -> "$sent envoi${if (sent > 1) "s" else ""} réussi${if (sent > 1) "s" else ""}" + (error?.let { " · $it" } ?: "")
                error != null -> error
                reached -> if (list.size > 1) "Tout est déjà sur les ordinateurs" else "Tout est déjà sur ${store.byFingerprint(list[0])?.name ?: "l'ordinateur"}"
                else -> null
            })
        }
    }

    /** Le résultat du dernier envoi n'a plus à être montré (écran quitté). */
    fun forgetManual() { _manual.update { if (it.sending) it else Manual() } }

    /** Ce qui reste à envoyer à au moins un ordinateur (sans réseau). [only] : un seul ordinateur. */
    fun pending(only: String? = null): List<LocalFile> {
        val targets = only?.let { listOfNotNull(store.byFingerprint(it)) } ?: store.autoComputers()
        val files = Source.entries.flatMap { store.files(it).orEmpty() }
        return files.filter { f -> targets.any { f.key !in store.sent(it.fingerprint) } }
    }

    /**
     * Photos à envoyer à [fp] : celles choisies dans l'onglet Photos d'abord, puis (si l'envoi automatique est
     * activé) toutes celles pas encore envoyées. Vide sans mot de passe.
     */
    fun pendingPhotos(fp: String, all: List<Photo>? = null): List<Photo> {
        if (app.secret.photoKey == null) return emptyList()
        val chosen = PhotoLibrary.chosen(context, fp)
        // Envoi automatique coupé et rien de choisi : la galerie n'est même pas lue
        if (!store.photosOn && chosen.isEmpty()) return emptyList()
        val list = all ?: PhotoLibrary.list(context)
        val first = if (chosen.isEmpty()) emptyList() else list.filter { it.key in chosen }
        if (!store.photosOn) return first
        val sent = PhotoLibrary.sent(context, fp)
        return first + list.filter { it.key !in sent && it.key !in chosen }
    }

    /** Ordinateurs qui attendent des photos : ceux des envois automatiques, et ceux à qui on en a choisi. */
    private fun photoTargets(): List<Computer> =
        (store.autoComputers() + store.computers.value.filter { PhotoLibrary.chosen(context, it.fingerprint).isNotEmpty() }).distinctBy { it.fingerprint }

    /** Ce que [c] a vraiment (noms en minuscules), ou null s'il ne répond pas. Pour l'onglet Photos. */
    suspend fun photosOn(c: Computer): Set<String>? = withContext(Dispatchers.IO) {
        if (!Network.onWifi(context)) return@withContext null
        suspend fun ask(): Set<String> { val a = api(c); return a.photoNames().also { contact(c, a) } }
        try { ask() } catch (e: ServerError) { null } catch (e: IOException) {
            if (discover(c)) runCatching { ask() }.getOrNull() else null
        }
    }

    /** Vérification demandée (bouton « Renvoyer celles qui manquent ») et possible. */
    private fun recheck(fp: String) = store.photosOn && app.secret.photoKey != null && PhotoLibrary.needsRecheck(context, fp)

    /** Nombre de photos qui restent à envoyer (au plus grand retard parmi les ordinateurs). */
    fun photosLeft(only: String? = null): Int {
        if (app.secret.photoKey == null) return 0
        val targets = only?.let { listOfNotNull(store.byFingerprint(it)) } ?: photoTargets()
        if (targets.isEmpty() || (!store.photosOn && targets.all { PhotoLibrary.chosen(context, it.fingerprint).isEmpty() })) return 0
        val all = PhotoLibrary.list(context)
        return targets.maxOfOrNull { pendingPhotos(it.fingerprint, all).size } ?: 0
    }

    /** Une seule connexion sécurisée par ordinateur, réutilisée (la refaire à chaque vérification coûte cher). */
    private val apis = java.util.concurrent.ConcurrentHashMap<Computer, Api>()
    private fun api(c: Computer) = apis.getOrPut(c) { Api(c, { store.lastPort(c.fingerprint) }) { store.lastIp(c.fingerprint) } }

    /** Retrouve un ordinateur par Bonjour (son IP a pu changer). True s'il est annoncé sur le réseau. */
    private suspend fun discover(c: Computer): Boolean {
        val found = Discovery.find(context, c.fingerprint) ?: return false
        found.ip?.let { store.setLastIp(c.fingerprint, it) }
        // Le port aussi peut changer (déjà pris au démarrage de l'ordinateur)
        store.setLastPort(c.fingerprint, found.port)
        api(c).forgetIp()
        return true
    }

    /** L'ordinateur se réveille chaque nuit : un envoi est prévu juste après son réveil. */
    private fun noteWake(c: Computer, wake: String?) {
        val changed = store.wake(c.fingerprint) != wake
        store.setWake(c.fingerprint, wake)
        if (changed) SyncWorker.scheduleWakes(context)
    }

    private fun contact(c: Computer, api: Api) {
        api.workingIp?.let { if (it != c.host) store.setLastIp(c.fingerprint, it) }
        store.setLastContact(c.fingerprint, System.currentTimeMillis())
    }

    /** Calendrimoi est installé (il reçoit les rendez-vous ajoutés sur l'ordinateur). */
    private fun hasCalendrimoi(): Boolean =
        runCatching { context.packageManager.getPackageInfo(CALENDRIMOI, 0); true }.getOrDefault(false)

    /**
     * Rendez-vous ajoutés sur l'ordinateur : on les passe à Calendrimoi tels quels (chiffrés avec son mot de passe
     * de sauvegarde, DomoTech ne peut pas les lire). Calendrimoi les applique, puis sa sauvegarde suivante dit à
     * l'ordinateur ce qui est fait.
     */
    private val lastRelay = java.util.concurrent.ConcurrentHashMap<String, Long>()

    private suspend fun relayCalendar(c: Computer, api: Api) {
        // Au plus une fois par minute et par ordinateur (l'écran d'accueil vérifie souvent)
        val now = System.currentTimeMillis()
        if (now - (lastRelay[c.fingerprint] ?: 0L) < 60_000 || !hasCalendrimoi()) return
        lastRelay[c.fingerprint] = now
        val data = try { api.calendarChanges() } catch (e: IOException) { null } ?: return
        context.sendBroadcast(android.content.Intent(CALENDRIMOI_ACTION).setPackage(CALENDRIMOI).putExtra("donnees", data))
        store.log("Calendrier : changements de ${c.name} passés à Calendrimoi")
    }

    /** Ordinateurs dont on rapporte les rendez-vous : ceux des envois automatiques. */
    suspend fun relayCalendars() {
        if (!hasCalendrimoi() || !Network.onWifi(context)) return
        for (c in store.autoComputers()) {
            val a = api(c)
            runCatching { relayCalendar(c, a); contact(c, a) }
        }
    }

    /** Vérifie que chaque ordinateur répond (écran d'accueil). */
    suspend fun check() {
        for (c in store.computers.value) check(c)
    }

    suspend fun check(c: Computer): ComputerState {
        val fp = c.fingerprint
        if (lock.isLocked && _states.value[fp] is ComputerState.Sending) return _states.value.getValue(fp)
        val s = when {
            !Network.onWifi(context) -> ComputerState.NoWifi
            else -> try {
                val a = api(c)
                val st = a.status()
                contact(c, a)
                noteWake(c, st.wake)
                if (store.auto(fp)) relayCalendar(c, a)
                ComputerState.Online(st.freeBytes, st.version)
            } catch (e: ServerError) {
                ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401)
            } catch (e: IOException) {
                if (e.cause is java.security.cert.CertificateException || e is javax.net.ssl.SSLException)
                    ComputerState.Error("Un autre appareil répond à la place de cet ordinateur. Rejumelle-le si tu as réinstallé DomoTech.", repair = true)
                else if (discover(c)) {
                    // Annoncé mais muet : il dort, ou l'IP vient de changer → un dernier essai
                    runCatching { api(c).let { a -> a.status().also { contact(c, a) } } }.fold(
                        { ComputerState.Online(it.freeBytes, it.version) },
                        { ComputerState.Asleep })
                } else ComputerState.Unreachable(store.lastContact(fp).takeIf { it > 0 })
            }
        }
        setState(fp, s)
        return s
    }

    /**
     * Passage automatique (arrière-plan) : respecte le réglage « quand envoyer ».
     * Ne fait aucune connexion s'il n'y a rien de neuf.
     */
    suspend fun runAuto(): SyncResult {
        val zone = ZoneId.systemDefault()
        val last = store.lastAutoRun.takeIf { it > 0 }?.let { LocalDateTime.ofInstant(Instant.ofEpochMilli(it), zone) }
        if (!store.schedule.allows(LocalDateTime.now(zone), last)) return SyncResult(0, 0, false)
        val r = run()
        if (r.reached) store.lastAutoRun = System.currentTimeMillis()
        return r
    }

    /**
     * Envoie tout ce qui est nouveau aux ordinateurs qui reçoivent les envois automatiques, ou seulement
     * à [only] (empreinte). Sans [force], aucune connexion s'il n'y a rien à envoyer.
     */
    suspend fun run(force: Boolean = false, only: String? = null): SyncResult = lock.withLock {
        // D'abord, les sauvegardes égarées sont remises dans le dossier de leur appli et de leur semaine
        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            val moved = runCatching { Tidy.run(context, store) }.getOrDefault(0)
            if (moved > 0) store.log(if (moved > 1) "$moved sauvegardes remises à leur place (appli / année / mois / semaine)" else "1 sauvegarde remise à sa place (appli / année / mois / semaine)")
        }
        val targets = only?.let { listOfNotNull(store.byFingerprint(it)) } ?: photoTargets()
        if (targets.isEmpty()) {
            return SyncResult(0, 0, false, if (store.computers.value.isEmpty()) "Pas d'ordinateur jumelé" else "Aucun ordinateur ne reçoit les envois automatiques")
        }
        // Dossier devenu inaccessible (autorisation retirée, dossier supprimé)
        Source.entries.filter { store.folder(it) != null && store.files(it) == null }.forEach {
            store.log("${it.label} : le dossier n'est plus accessible, choisis-le à nouveau dans Réglages", error = true)
        }
        if (!force && pending(only).isEmpty() && photosLeft(only) == 0 && targets.none { recheck(it.fingerprint) }) return SyncResult(0, 0, false)
        if (!Network.onWifi(context)) {
            targets.forEach { setState(it.fingerprint, ComputerState.NoWifi) }
            return SyncResult(0, 0, false, "Pas sur le Wi-Fi")
        }
        var sent = 0; var failed = 0; var reached = false; var error: String? = null
        for (c in targets) {
            // Ordinateur sans envois automatiques : seulement les photos choisies pour lui
            val r = runOne(c, force, photosOnly = only == null && !store.auto(c.fingerprint))
            sent += r.sent; failed += r.failed; reached = reached || r.reached
            if (r.error != null) error = if (targets.size > 1) "${c.name} : ${r.error}" else r.error
        }
        SyncResult(sent, failed, reached, error)
    }

    private suspend fun runOne(computer: Computer, force: Boolean, photosOnly: Boolean = false): SyncResult {
        val fp = computer.fingerprint
        if (!force && (photosOnly || pending(fp).isEmpty()) && pendingPhotos(fp).isEmpty() && !recheck(fp)) return SyncResult(0, 0, false)
        var api = api(computer)
        val status = try {
            api.status()
        } catch (e: ServerError) {
            store.log("${computer.name} : ${e.message ?: "erreur"}", error = true)
            setState(fp, ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401))
            return SyncResult(0, 0, true, e.message)
        } catch (e: IOException) {
            if (!discover(computer)) {
                setState(fp, ComputerState.Unreachable(store.lastContact(fp).takeIf { it > 0 }))
                return SyncResult(0, 0, false, "injoignable")
            }
            api = api(computer)
            try { api.status() } catch (e2: IOException) {
                setState(fp, ComputerState.Asleep)
                return SyncResult(0, 0, false, "il dort")
            }
        }
        contact(computer, api)
        noteWake(computer, status.wake)
        if (!photosOnly) relayCalendar(computer, api)

        val to = if (store.computers.value.size > 1) " → ${computer.name}" else ""
        var sent = 0; var failed = 0; var error: String? = null
        for (s in Source.entries) {
            if (photosOnly) break
            val files = store.files(s) ?: continue
            val todo = Plan.toSend(files, store.sent(fp), null)
            if (todo.isEmpty()) continue
            // Ce que l'ordinateur a déjà (après une réinstallation du téléphone, par exemple)
            val remote = try { api.inventory(s.id) } catch (e: IOException) { null }
            store.markSent(fp, Plan.alreadyThere(files, store.sent(fp), remote).map { it.key })
            val list = Plan.toSend(files, store.sent(fp), remote)
            list.forEachIndexed { i, f ->
                setState(fp, ComputerState.Sending("${s.label} ${i + 1}/${list.size}"))
                try {
                    val uri = Uri.parse(f.uri)
                    val open = { context.contentResolver.openInputStream(uri) ?: throw IOException("fichier illisible") }
                    val sha = Api.sha256(open)
                    val stored = api.upload(s.id, s.uploadName(f.name, f.modified), f.size, sha, open) { }
                    store.markSent(fp, listOf(f.key))
                    store.setLastSent(s, f.name)
                    store.log("${s.label} : ${f.name} envoyé$to" + if (stored != f.name) " (gardé sous « $stored »)" else "")
                    sent++
                } catch (e: ServerError) {
                    failed++; error = e.message
                    store.log("${s.label} : ${f.name} refusé$to : ${e.message}", error = true)
                    if (e.code == 401 || e.code == 507) {
                        setState(fp, ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401))
                        return SyncResult(sent, failed, true, error)
                    }
                } catch (e: IOException) {
                    failed++; error = "Envoi interrompu (${e.message})"
                    store.log("${s.label} : ${f.name} pas envoyé$to, nouvel essai plus tard", error = true)
                    setState(fp, ComputerState.Unreachable(store.lastContact(fp)))
                    return SyncResult(sent, failed, true, error)
                }
            }
        }
        // Photos et vidéos : chiffrées ici, puis envoyées (les plus récentes d'abord)
        val p = sendPhotos(computer, api, to)
        sent += p.sent; failed += p.failed
        if (p.error != null) error = p.error
        if (p.stop) return SyncResult(sent, failed, true, error)
        store.setLastContact(fp, System.currentTimeMillis())
        setState(fp, runCatching { api.status() }.fold({ ComputerState.Online(it.freeBytes, it.version) }, { ComputerState.Online(null, null) }))
        return SyncResult(sent, failed, true, error)
    }

    /**
     * Demande des statistiques (JSON brut) au premier ordinateur qui répond. Retrouve son adresse par
     * Bonjour si elle a changé. Les erreurs ont un message en français clair.
     */
    suspend fun stats(source: String, period: String, date: String, keepPartial: Boolean = false): String {
        val list = store.computers.value
        if (list.isEmpty()) throw IOException("Aucun ordinateur jumelé.")
        if (!Network.onWifi(context)) throw IOException("Le téléphone n'est pas sur le Wi-Fi de la maison.")
        // Ceux qui reçoivent les envois automatiques d'abord : ce sont eux qui ont les dernières sauvegardes
        val ordered = list.sortedByDescending { store.auto(it.fingerprint) }
        var best: IOException? = null
        for (c in ordered) {
            try {
                return statsFrom(c, source, period, date, keepPartial)
            } catch (e: IOException) {
                // Une réponse de l'ordinateur (pas de sauvegarde, mot de passe…) passe avant « ne répond pas »
                if (best == null || (best !is ServerError && e is ServerError)) best = e
            }
        }
        throw best ?: IOException("L'ordinateur ne répond pas.")
    }

    private suspend fun statsFrom(c: Computer, source: String, period: String, date: String, keepPartial: Boolean): String {
        val unreachable = if (store.computers.value.size > 1) "Aucun ordinateur ne répond : ils sont peut-être éteints ou en veille."
            else "L'ordinateur ne répond pas : il est peut-être éteint ou en veille."
        try {
            val a = api(c)
            return a.stats(source, period, date, keepPartial).also { contact(c, a) }
        } catch (e: ServerError) {
            // Ancienne version de l'Entrepôt sur l'ordinateur : pas encore de statistiques à donner
            if (e.code == 404 && e.message == Errors.forCode(404, null))
                throw IOException("Mets à jour DomoTech sur ${c.name} pour voir les statistiques ici.")
            throw e
        } catch (e: IOException) {
            if (e.cause is java.security.cert.CertificateException || e is javax.net.ssl.SSLException)
                throw IOException("Un autre appareil répond à la place de ${c.name}. Rejumelle-le dans Réglages.")
            if (!discover(c)) throw IOException(unreachable)
            try {
                val a = api(c)
                return a.stats(source, period, date, keepPartial).also { contact(c, a) }
            } catch (e2: ServerError) {
                throw e2
            } catch (e2: IOException) {
                throw IOException(unreachable)
            }
        }
    }

    /**
     * Renvoie sur le téléphone les sauvegardes récentes de [s] qui y manquent (téléphone changé, fichiers
     * effacés…), parmi les [Source.keeps] plus récentes de l'ordinateur : l'appli effacerait les plus
     * anciennes de toute façon. Renvoie le nombre de fichiers récupérés.
     */
    suspend fun recover(s: Source): Int = withContext(Dispatchers.IO) {
        val folder = store.folder(s) ?: throw IOException("Choisis d'abord le dossier de ${s.label}.")
        val here = store.files(s)?.map { it.name.lowercase() }?.toSet() ?: throw IOException("Dossier inaccessible : choisis-le à nouveau.")
        val list = store.computers.value
        if (list.isEmpty()) throw IOException("Aucun ordinateur jumelé.")
        if (!Network.onWifi(context)) throw IOException("Le téléphone n'est pas sur le Wi-Fi de la maison.")
        var last: IOException? = null
        for (c in list.sortedByDescending { store.auto(it.fingerprint) }) {
            try {
                var a = api(c)
                val remote = try { a.inventory(s.id) } catch (e: IOException) {
                    if (e is ServerError || !discover(c)) throw e
                    a = api(c); a.inventory(s.id)
                }
                val recent = remote.filter { s.accepts(it.name) }.sortedByDescending { Tidy.dateIn(it.name) ?: java.time.LocalDate.MIN }.take(s.keeps)
                var n = 0
                for (f in recent.filter { it.name.lowercase() !in here }) {
                    val data = a.download(s.id, f.name)
                    if (!Tidy.place(context, folder, f.name, data)) throw IOException("DomoTech ne peut pas écrire dans ce dossier : touche « Changer » et choisis-le à nouveau.")
                    n++
                }
                contact(c, a)
                if (n > 0) { store.log("${s.label} : $n sauvegarde${if (n > 1) "s" else ""} récupérée${if (n > 1) "s" else ""} depuis ${c.name}"); store.changed() }
                return@withContext n
            } catch (e: IOException) { last = e }
        }
        throw last ?: IOException("L'ordinateur ne répond pas.")
    }

    private companion object { const val SMALL = 24L shl 20 }

    private class PhotoRun(val sent: Int, val failed: Int, val error: String?, val stop: Boolean)

    private suspend fun sendPhotos(computer: Computer, api: Api, to: String): PhotoRun = withContext(Dispatchers.IO) {
        val fp = computer.fingerprint
        val key = app.secret.photoKey ?: return@withContext PhotoRun(0, 0, null, false)
        val all = PhotoLibrary.list(context)
        // Photos choisies qui ne sont plus dans la galerie : oubliées
        val chosen = PhotoLibrary.chosen(context, fp)
        PhotoLibrary.unchoose(context, fp, chosen - all.map { it.key }.toSet())
        var todo = pendingPhotos(fp, all)
        val recheck = recheck(fp)
        if (todo.isEmpty() && !recheck) return@withContext PhotoRun(0, 0, null, false)
        val names = PhotoLibrary.uploadNames(all)
        // Ce que l'ordinateur a déjà (téléphone réinstallé…) : pas renvoyé
        val there = try { api.photoNames() } catch (e: ServerError) {
            if (e.code == 404) {
                store.log("Photos : mets à jour DomoTech sur ${computer.name} pour qu'il puisse les recevoir", error = true)
                return@withContext PhotoRun(0, 0, null, false)
            }
            return@withContext PhotoRun(0, 0, "Photos : ${e.message}", false)
        } catch (e: IOException) { return@withContext PhotoRun(0, 0, "Photos : ${e.message}", false) }
        if (recheck) {
            // Photos comptées comme envoyées mais absentes de l'ordinateur (effacées là-bas) : renvoyées
            val sentKeys = PhotoLibrary.sent(context, fp)
            val missing = all.filter { it.key in sentKeys && (names[it.id] ?: it.name).lowercase() !in there }
            PhotoLibrary.unmark(context, fp, missing.map { it.key }.toSet())
            PhotoLibrary.doneRecheck(context, fp)
            store.log(if (missing.isEmpty()) "Photos : rien ne manque$to" else "Photos : ${missing.size} absente${if (missing.size > 1) "s" else ""} de l'ordinateur, renvoyée${if (missing.size > 1) "s" else ""}$to")
            todo = pendingPhotos(fp, all)
        }
        // Déjà sur l'ordinateur : passées, sauf celles choisies (renvoi demandé : elles remplacent la copie)
        val known = todo.filter { it.key !in chosen && (names[it.id] ?: it.name).lowercase() in there }
        PhotoLibrary.markSent(context, fp, known.map { it.key })
        todo = todo - known.toSet()
        var sent = 0; var failed = 0
        todo.forEachIndexed { i, ph ->
            setState(fp, ComputerState.Sending("Photos ${i + 1}/${todo.size}"))
            val name = names[ph.id] ?: ph.name
            try {
                val uri = PhotoLibrary.openUri(context, ph)
                val prefix = PhotoCrypto.newPrefix()
                // La taille lue peut différer de celle annoncée par la galerie : on lit la vraie
                val length = context.contentResolver.openAssetFileDescriptor(uri, "r")?.use { it.length.takeIf { l -> l >= 0 } } ?: ph.size
                fun write(out: java.io.OutputStream) {
                    (context.contentResolver.openInputStream(uri) ?: throw IOException("photo illisible")).use { input ->
                        PhotoCrypto.encrypt(input.buffered(1 shl 16), length, out, key, prefix)
                    }
                }
                val replace = ph.key in chosen && name.lowercase() in there
                if (length <= SMALL) {
                    // Photo : chiffrée une seule fois, en mémoire (empreinte puis envoi du même résultat)
                    val data = okio.Buffer()
                    write(data.outputStream())
                    api.uploadPhoto(name, ph.day, data.size, data.sha256().hex(), replace) { data.copyTo(it) }
                } else {
                val md = java.security.MessageDigest.getInstance("SHA-256")
                java.security.DigestOutputStream(object : java.io.OutputStream() { override fun write(b: Int) {}; override fun write(b: ByteArray, off: Int, len: Int) {} }, md).use { write(it) }
                val sha = md.digest().joinToString("") { "%02x".format(it) }
                api.uploadPhoto(name, ph.day, PhotoCrypto.encryptedSize(length), sha, replace) { write(it) }
                }
                PhotoLibrary.markSent(context, fp, listOf(ph.key))
                PhotoLibrary.unchoose(context, fp, setOf(ph.key))
                sent++
            } catch (e: ServerError) {
                failed++
                store.log("Photos : $name refusée$to : ${e.message}", error = true)
                if (e.code == 401 || e.code == 507) {
                    setState(fp, ComputerState.Error(e.message ?: "Erreur", repair = e.code == 401))
                    return@withContext PhotoRun(sent, failed, e.message, true)
                }
            } catch (e: SecurityException) {
                failed++ // photo d'une autre appli devenue inaccessible : passée
                PhotoLibrary.unchoose(context, fp, setOf(ph.key))
            } catch (e: IOException) {
                failed++
                if (sent > 0) store.log("Photos : $sent envoyée${if (sent > 1) "s" else ""}$to")
                store.log("Photos : envoi interrompu$to, la suite plus tard", error = true)
                setState(fp, ComputerState.Unreachable(store.lastContact(fp)))
                return@withContext PhotoRun(sent, failed, "Envoi des photos interrompu (${e.message})", true)
            }
        }
        if (sent > 0) store.log("Photos : $sent envoyée${if (sent > 1) "s" else ""}, chiffrée${if (sent > 1) "s" else ""}$to")
        PhotoRun(sent, failed, null, false)
    }
}
