package app.entrepot.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import app.entrepot.BuildConfig
import app.entrepot.net.Http
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.Request
import org.json.JSONObject
import java.io.File

/**
 * Mises à jour d'Entrepôt depuis les releases GitHub du dépôt public
 * (`entrepotUpdateRepo` dans gradle.properties). Aucun compte ni jeton :
 * une simple lecture de la dernière release, puis l'installation par Android.
 */
class Updater(private val context: Context) {

    data class Release(val version: String, val notes: String, val apkUrl: String, val sizeBytes: Long)

    sealed interface State {
        data object Idle : State
        data object Checking : State
        data object UpToDate : State
        /** [note] : explication affichée quand une installation précédente n'a pas abouti. */
        data class Available(val release: Release, val note: String? = null) : State
        data class Downloading(val release: Release, val progress: Float) : State
        data object Installing : State
        data class Error(val message: String) : State
    }

    private val _state = MutableStateFlow<State>(State.Idle)
    val state: StateFlow<State> = _state.asStateFlow()

    val enabled: Boolean get() = BuildConfig.UPDATE_REPO.isNotBlank()

    /** Version en cours d'installation : si Android ne l'installe pas, on revient à « Installer ». */
    @Volatile private var installing: Release? = null
    /** L'appli a été masquée (fenêtre de confirmation d'Android) pendant l'installation. */
    @Volatile private var hiddenWhileInstalling = false
    /** Numéro de la tentative en cours : une attente d'une tentative précédente ne la touche pas. */
    @Volatile private var attempt = 0
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + Dispatchers.Main)

    private var lastCheck = 0L

    /** À l'ouverture de l'écran : au plus une fois par heure, et jamais pendant un téléchargement ou une installation. */
    suspend fun checkIfDue() {
        val s = _state.value
        if (!enabled || s is State.Downloading || s is State.Installing || s is State.Checking) return
        val now = android.os.SystemClock.elapsedRealtime()
        if (lastCheck > 0 && now - lastCheck < 3_600_000L && s !is State.Error) return
        lastCheck = now
        check()
    }

    suspend fun check() = withContext(Dispatchers.IO) {
        if (!enabled) return@withContext
        _state.value = State.Checking
        _state.value = try {
            val json = Http.client.newCall(
                Request.Builder().url("https://api.github.com/repos/${BuildConfig.UPDATE_REPO}/releases/latest")
                    .header("User-Agent", Http.userAgent)
                    .header("Accept", "application/vnd.github+json")
                    .build()
            ).execute().use { r ->
                // Pas encore de version publiée : rien à installer
                if (r.code == 404) null
                else if (!r.isSuccessful) error(httpText(r.code))
                else JSONObject(r.body.string())
            } ?: return@withContext run { _state.value = State.UpToDate }
            val version = json.getString("tag_name").removePrefix("v")
            if (compare(version, BuildConfig.VERSION_NAME) <= 0) {
                State.UpToDate
            } else {
                val assets = json.getJSONArray("assets")
                val apks = (0 until assets.length()).map { assets.getJSONObject(it) }
                    .filter { it.getString("name").endsWith(".apk") }
                // Un seul APK pour tous les téléphones (sinon celui de l'architecture du téléphone)
                val abi = Build.SUPPORTED_ABIS.firstOrNull { a -> apks.any { it.getString("name").contains(a) } }
                val asset = apks.firstOrNull { abi != null && it.getString("name").contains(abi) } ?: apks.firstOrNull()
                    ?: error("Aucun APK dans cette version")
                // Nouveautés de toutes les versions depuis celle installée (pas seulement la dernière)
                val notes = runCatching { allNotesSince(BuildConfig.VERSION_NAME) }.getOrNull()?.ifBlank { null } ?: json.optString("body")
                State.Available(
                    Release(version, notes, asset.getString("browser_download_url"), asset.optLong("size"))
                )
            }
        } catch (t: Throwable) {
            State.Error(friendly(t))
        }
    }

    /** Notes des versions publiées plus récentes que [current], de la plus récente à la plus ancienne. */
    private fun allNotesSince(current: String): String {
        val body = Http.client.newCall(
            Request.Builder().url("https://api.github.com/repos/${BuildConfig.UPDATE_REPO}/releases?per_page=30")
                .header("User-Agent", Http.userAgent)
                .header("Accept", "application/vnd.github+json")
                .build()
        ).execute().use { r -> if (!r.isSuccessful) error(httpText(r.code)); r.body.string() }
        return changelog(org.json.JSONArray(body), current)
    }

    /** Télécharge l'APK puis demande à Android de l'installer (confirmation de l'utilisateur). */
    suspend fun downloadAndInstall(release: Release) = withContext(Dispatchers.IO) {
        // Double appui sur « Installer » : une seule installation à la fois
        if (busy.getAndSet(true)) return@withContext
        try {
            val dir = File(context.cacheDir, "update").apply { mkdirs() }
            val file = File(dir, "entrepot-${release.version}.apk")
            // Anciennes versions téléchargées : inutiles
            dir.listFiles()?.filter { it.name != file.name }?.forEach { it.delete() }
            // Déjà téléchargée en entier (installation refusée ou interrompue) : pas besoin de recommencer
            val complete = release.sizeBytes > 0 && file.length() == release.sizeBytes
            if (!complete) download(release, file)
            installing = release
            hiddenWhileInstalling = false
            val mine = ++attempt
            _state.value = State.Installing
            // Confirmation déjà demandée pour cette version et laissée ouverte en arrière-plan
            // (retour à l'accueil) : on la remontre plutôt que d'en créer une autre
            if (!reshowPending(release.version)) install(file, release.version)
            // Confirmation demandée : un nouvel essai (après un refus) doit rester possible
            busy.set(false)
            // Si la fenêtre de confirmation d'Android n'apparaît jamais, on ne laisse pas tourner indéfiniment
            delay(INSTALL_TIMEOUT_MS)
            if (attempt == mine && _state.value == State.Installing) backToInstall(context.getString(app.entrepot.R.string.update_install_stuck))
        } catch (t: Throwable) {
            installing = null
            _state.value = State.Error(friendly(t))
        } finally {
            busy.set(false)
        }
    }

    private val busy = java.util.concurrent.atomic.AtomicBoolean(false)

    /** Télécharge l'APK dans un fichier temporaire, renommé seulement une fois complet. */
    private fun download(release: Release, file: File) {
            _state.value = State.Downloading(release, 0f)
            val part = File(file.parentFile, file.name + ".part").apply { delete() }
            file.delete()
            Http.client.newCall(Request.Builder().url(release.apkUrl).header("User-Agent", Http.userAgent).build())
                .execute().use { r ->
                    if (!r.isSuccessful) error(httpText(r.code))
                    val total = r.body.contentLength().takeIf { it > 0 } ?: release.sizeBytes
                    r.body.byteStream().use { input ->
                        part.outputStream().use { out ->
                            val buf = ByteArray(64 * 1024)
                            var done = 0L
                            var lastEmit = 0L
                            while (true) {
                                val n = input.read(buf)
                                if (n < 0) break
                                out.write(buf, 0, n)
                                done += n
                                if (done - lastEmit > 512 * 1024 && total > 0) {
                                    lastEmit = done
                                    _state.value = State.Downloading(release, done.toFloat() / total)
                                }
                            }
                        }
                    }
                }
            if (!part.renameTo(file)) error("Téléchargement incomplet")
    }

    /** Fenêtre de confirmation d'Android en attente : session, version, et l'écran à rouvrir. */
    private data class Pending(val sessionId: Int, val version: String, val confirm: Intent)
    @Volatile private var pending: Pending? = null
    @Volatile private var committing: Pair<Int, String>? = null

    /** Appelé par [InstallReceiver] quand Android demande la confirmation de l'utilisateur. */
    internal fun onConfirmationNeeded(sessionId: Int, confirm: Intent) {
        val c = committing
        if (c != null && c.first == sessionId) pending = Pending(sessionId, c.second, confirm)
    }

    private fun reshowPending(version: String): Boolean {
        val p = pending ?: return false
        val alive = p.version == version && context.packageManager.packageInstaller.getSessionInfo(p.sessionId) != null
        if (!alive) { pending = null; return false }
        return runCatching { context.startActivity(Intent(p.confirm).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess
    }

    private fun install(apk: File, version: String) {
        pending = null
        val installer = context.packageManager.packageInstaller
        // Demandes d'installation restées en attente (confirmation fermée, appli coupée…) :
        // Android refuserait la nouvelle (« duplicate package in pending install request »)
        installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
        }
        val id = installer.createSession(params)
        committing = id to version
        installer.openSession(id).use { session ->
            session.openWrite("entrepot.apk", 0, apk.length()).use { out ->
                apk.inputStream().use { it.copyTo(out) }
                session.fsync(out)
            }
            val intent = Intent(context, InstallReceiver::class.java)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0)
            session.commit(PendingIntent.getBroadcast(context, id, intent, flags).intentSender)
        }
    }

    /** Installation refusée, annulée ou bloquée : le fichier est gardé et « Installer » revient. */
    internal fun onInstallFailed(message: String?, keepFile: Boolean = true) {
        // Fichier refusé par Android (abîmé, invalide…) : on le retélécharge la prochaine fois
        if (!keepFile) File(context.cacheDir, "update").listFiles()?.forEach { it.delete() }
        backToInstall(message?.takeIf { it.isNotBlank() } ?: context.getString(app.entrepot.R.string.update_install_canceled))
    }

    private fun backToInstall(note: String) {
        val r = installing
        installing = null
        hiddenWhileInstalling = false
        _state.value = if (r != null) State.Available(r, note) else State.Error(note)
    }

    /** L'appli passe en arrière-plan (ex. la fenêtre de confirmation d'Android s'ouvre). */
    fun onAppHidden() {
        if (_state.value == State.Installing) hiddenWhileInstalling = true
    }

    /**
     * Retour dans l'appli : si la confirmation d'Android a été fermée sans installer (refus),
     * on repropose « Installer » au lieu de laisser tourner. Une installation acceptée ferme
     * l'appli entre-temps, d'où le court délai.
     */
    fun onAppVisible() {
        if (_state.value != State.Installing || !hiddenWhileInstalling) return
        val mine = attempt
        scope.launch {
            delay(RETURN_GRACE_MS)
            if (attempt == mine && _state.value == State.Installing && hiddenWhileInstalling) {
                backToInstall(context.getString(app.entrepot.R.string.update_install_canceled))
            }
        }
    }

    companion object {
        private const val INSTALL_TIMEOUT_MS = 45_000L
        private const val RETURN_GRACE_MS = 2_500L

        /**
         * Nouveautés cumulées : « Version x.y.z » suivie de ses notes, pour chaque version publiée
         * (ni brouillon ni préversion) plus récente que [current].
         */
        fun changelog(releases: org.json.JSONArray, current: String): String =
            (0 until releases.length()).map { releases.getJSONObject(it) }
                .filter { !it.optBoolean("draft") && !it.optBoolean("prerelease") }
                .map { it.optString("tag_name").removePrefix("v") to it.optString("body").trim() }
                .filter { (v, _) -> v.isNotBlank() && compare(v, current) > 0 }
                .sortedWith { a, b -> compare(b.first, a.first) }
                .joinToString("\n\n") { (v, notes) -> "Version $v" + if (notes.isBlank()) "" else "\n" + notes }

        /** Compare deux versions « x.y.z ». */
        fun compare(a: String, b: String): Int {
            val pa = a.split(".").map { it.toIntOrNull() ?: 0 }
            val pb = b.split(".").map { it.toIntOrNull() ?: 0 }
            for (i in 0 until maxOf(pa.size, pb.size)) {
                val d = (pa.getOrElse(i) { 0 }).compareTo(pb.getOrElse(i) { 0 })
                if (d != 0) return d
            }
            return 0
        }
    }
}

/** Reçoit le résultat de l'installation ; affiche la confirmation système si besoin. */
class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                val session = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
                if (confirm != null) (context.applicationContext as? app.entrepot.EntrepotApp)?.updater?.onConfirmationNeeded(session, Intent(confirm))
                val shown = confirm != null && runCatching {
                    context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }.isSuccess
                if (!shown) (context.applicationContext as? app.entrepot.EntrepotApp)?.updater
                    ?.onInstallFailed(context.getString(app.entrepot.R.string.update_install_stuck))
            }
            PackageInstaller.STATUS_SUCCESS -> Unit // l'appli est relancée par le système
            // Refus de l'utilisateur : le fichier est bon, on le garde pour « Installer »
            PackageInstaller.STATUS_FAILURE_ABORTED -> (context.applicationContext as? app.entrepot.EntrepotApp)?.updater
                ?.onInstallFailed(null)
            else -> (context.applicationContext as? app.entrepot.EntrepotApp)?.updater
                ?.onInstallFailed(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE), keepFile = false)
        }
    }
}

/** Message compréhensible pour une vérification ou un téléchargement qui échoue. */
internal fun friendly(t: Throwable): String = when (t) {
    is java.net.UnknownHostException, is java.net.ConnectException, is java.net.NoRouteToHostException ->
        "Pas d'accès à Internet. Vérifie ta connexion, ou l'autorisation « Réseau » de DomoTech dans les réglages d'Android."
    is java.net.SocketTimeoutException -> "La connexion est trop lente ou a été coupée. Réessaie un peu plus tard."
    else -> t.message ?: t.javaClass.simpleName
}

/** Refus de GitHub expliqué en clair, plutôt qu'un code. */
internal fun httpText(code: Int): String = when (code) {
    403, 429 -> "Trop de vérifications en peu de temps : GitHub demande d'attendre environ une heure."
    404 -> "Aucune version trouvée sur GitHub pour l'instant."
    else -> "GitHub ne répond pas correctement (code $code). À réessayer un peu plus tard."
}
