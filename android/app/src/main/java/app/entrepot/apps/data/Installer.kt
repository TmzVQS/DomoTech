package app.entrepot.apps.data

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.Request
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/**
 * Téléchargement et installation des applis, une à la fois (Android ne montre qu'une confirmation
 * à la fois). Les applis installées par Dépôt se mettent ensuite à jour sans confirmation
 * (Android 12 et plus) ; sinon Android demande de confirmer.
 */
class Installer(private val context: Context, private val catalog: Catalog, private val maxDownloads: () -> Int) {

    /** Où en est une appli (clé : son dépôt). */
    sealed interface Task {
        data object Queued : Task
        data class Downloading(val done: Long, val total: Long) : Task {
            val progress: Float get() = if (total > 0) (done.toFloat() / total).coerceIn(0f, 1f) else 0f
        }
        /** Téléchargée : attend que l'installation précédente se termine (Android en fait une à la fois). */
        data object ReadyToInstall : Task
        /** [confirmable] : Android a demandé une confirmation, qu'on peut réafficher si sa fenêtre a disparu. */
        data class Installing(val confirmable: Boolean = false) : Task
        /** Android attend la confirmation (fenêtre fermée sans répondre, ou appli passée en arrière-plan). */
        data object WaitingConfirmation : Task
    }

    /** Résultat d'une installation. */
    sealed interface Outcome {
        data object Success : Outcome
        data object Canceled : Outcome
        /** Il faut confirmer (installation lancée en arrière-plan) : rien n'est installé. */
        data object NeedsUser : Outcome
        data class Failed(val message: String) : Outcome
    }

    private val _tasks = MutableStateFlow<Map<String, Task>>(emptyMap())
    val tasks: StateFlow<Map<String, Task>> = _tasks.asStateFlow()

    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 8)
    /** Messages à montrer une fois (installation réussie, échec…). */
    val messages: SharedFlow<String> = _messages.asSharedFlow()

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    /** Installations : une à la fois. Téléchargements : plusieurs en même temps (réglage, 1 à 6). */
    private val lock = Mutex()
    private val downloading = MutableStateFlow(0)
    private val jobs = ConcurrentHashMap<String, Job>()

    private class Waiting(val repo: String, val background: Boolean, val result: CompletableDeferred<Outcome>) {
        @Volatile var confirm: Intent? = null
    }
    private val sessions = ConcurrentHashMap<Int, Waiting>()

    init {
        // Demandes restées ouvertes (appli fermée pendant une installation) : Android refuserait les suivantes
        runCatching {
            val pi = context.packageManager.packageInstaller
            pi.mySessions.forEach { runCatching { pi.abandonSession(it.sessionId) } }
        }
    }

    /** Attend une place de téléchargement libre (au plus [maxDownloads] en même temps). */
    private suspend fun <T> downloadSlot(block: suspend () -> T): T {
        while (true) {
            val limit = maxDownloads().coerceIn(1, 6)
            downloading.first { it < limit }
            val cur = downloading.value
            if (cur < limit && downloading.compareAndSet(cur, cur + 1)) break
        }
        try { return block() } finally { downloading.update { it - 1 } }
    }

    /** Ajoute des applis à installer ou mettre à jour (Dépôt lui-même toujours en dernier : il redémarre). */
    fun enqueue(apps: List<RemoteApp>) {
        val sorted = apps.filter { it.repo !in _tasks.value }.sortedBy { it.packageName == context.packageName }
        _tasks.update { m -> m + sorted.associate { it.repo to Task.Queued } }
        sorted.forEach { app ->
            val job = scope.launch(start = kotlinx.coroutines.CoroutineStart.LAZY) { runCatching { install(app, background = false) } }
            jobs[app.repo] = job
            job.invokeOnCompletion { jobs.remove(app.repo, job); _tasks.update { it - app.repo } }
            job.start()
        }
    }

    /** Annule le téléchargement, l'attente ou la demande de confirmation d'une appli. */
    fun cancel(repo: String) {
        sessions.entries.firstOrNull { it.value.repo == repo }?.let { (id, w) ->
            runCatching { context.packageManager.packageInstaller.abandonSession(id) }
            w.result.complete(Outcome.Canceled)
        }
        jobs[repo]?.cancel() ?: _tasks.update { it - repo }
    }

    /** Remontre la fenêtre de confirmation d'Android (fermée sans répondre). */
    fun showConfirmation(repo: String) {
        val w = sessions.values.firstOrNull { it.repo == repo } ?: return
        val i = w.confirm ?: return
        if (runCatching { context.startActivity(Intent(i).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess) {
            _tasks.update { it + (repo to Task.Installing(confirmable = true)) }
        }
    }

    /**
     * Retour dans Dépôt (écran rallumé, appli rouverte) : la confirmation d'Android restée en attente
     * s'affiche d'elle-même, sans avoir à toucher « Installer ».
     */
    fun resumePending() {
        // Fenêtre jamais affichée (Dépôt en arrière-plan) ou laissée derrière (écran éteint, autre appli ouverte)
        _tasks.value.filterValues { it == Task.WaitingConfirmation || (it is Task.Installing && it.confirmable) }
            .keys.firstOrNull()?.let { showConfirmation(it) }
    }

    /** Installation lancée par la vérification en arrière-plan : réussit seulement si Android n'a rien à demander. */
    suspend fun installInBackground(app: RemoteApp): Outcome = install(app, background = true)

    private suspend fun install(app: RemoteApp, background: Boolean): Outcome = withContext(Dispatchers.IO) {
        val outcome = try {
            val file = downloadSlot { download(app) }
            set(app.repo, Task.ReadyToInstall)
            // Dépôt lui-même en dernier : son installation le redémarre et couperait les autres
            if (app.packageName == context.packageName) while (jobs.keys.any { it != app.repo }) kotlinx.coroutines.delay(300)
            lock.withLock {
                set(app.repo, Task.Installing())
                commit(app, file, background)
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            Outcome.Canceled
        } catch (t: Throwable) {
            Outcome.Failed(friendly(t))
        }
        if (!background) when (outcome) {
            Outcome.Success -> _messages.tryEmit("${label(app)} ${app.version} installée")
            is Outcome.Failed -> _messages.tryEmit("${label(app)} : ${outcome.message}")
            else -> {}
        }
        if (background) _tasks.update { it - app.repo }
        outcome
    }

    private fun label(app: RemoteApp) = Installed.label(context, app.packageName) ?: app.name

    private fun set(repo: String, t: Task) = _tasks.update { it + (repo to t) }

    /** APK téléchargé dans le cache (gardé s'il est déjà complet : installation refusée puis relancée). */
    private suspend fun download(app: RemoteApp): File {
        val dir = File(context.cacheDir, "apk").apply { mkdirs() }
        val file = File(dir, "${app.repo.substringAfter('/')}-${app.version}.apk")
        // Autres versions de cette appli : inutiles
        dir.listFiles()?.filter { it.name.startsWith(app.repo.substringAfter('/') + "-") && it != file && !it.name.endsWith(".part") }?.forEach { it.delete() }
        if (app.apkSize > 0 && file.length() == app.apkSize) return file
        set(app.repo, Task.Downloading(0, app.apkSize))
        val part = File(dir, file.name + ".part").apply { delete() }
        val call = catalog.client.newCall(Request.Builder().url(app.apkUrl).header("User-Agent", catalog.userAgent).build())
        val job = kotlinx.coroutines.currentCoroutineContext()[Job]
        val handle = job?.invokeOnCompletion { if (it != null) call.cancel() }
        try {
            call.execute().use { r ->
                if (!r.isSuccessful) throw UserMessage("Téléchargement impossible (${r.code}).")
                val total = r.body.contentLength().takeIf { it > 0 } ?: app.apkSize
                r.body.byteStream().use { input ->
                    part.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        var done = 0L; var last = 0L
                        while (true) {
                            kotlinx.coroutines.currentCoroutineContext().ensureActive()
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            done += n
                            // Affichage au plus 4 fois par seconde
                            val now = android.os.SystemClock.elapsedRealtime()
                            if (now - last >= 250) { last = now; set(app.repo, Task.Downloading(done, total)) }
                        }
                        if (total > 0 && done != total) throw UserMessage("Téléchargement incomplet. Réessaie.")
                    }
                }
            }
        } catch (t: Throwable) {
            part.delete(); throw t
        } finally {
            handle?.dispose()
        }
        if (!part.renameTo(file)) throw UserMessage("Impossible d'enregistrer le fichier téléchargé.")
        return file
    }

    private suspend fun commit(app: RemoteApp, apk: File, background: Boolean): Outcome {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            app.packageName?.let { setAppPackageName(it) }
            setSize(apk.length())
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        val waiting = Waiting(app.repo, background, CompletableDeferred())
        sessions[id] = waiting
        try {
            installer.openSession(id).use { session ->
                session.openWrite("base.apk", 0, apk.length()).use { out ->
                    apk.inputStream().use { it.copyTo(out, 1 shl 16) }
                    session.fsync(out)
                }
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
                session.commit(PendingIntent.getBroadcast(context, id, Intent(context, InstallReceiver::class.java), flags).intentSender)
            }
            val outcome = waiting.result.await()
            // Fichier gardé seulement si l'installation est à refaire (refus) ; sinon il ne sert plus
            if (outcome !is Outcome.Canceled && outcome !is Outcome.NeedsUser) apk.delete()
            return outcome
        } catch (t: Throwable) {
            runCatching { installer.abandonSession(id) }
            throw t
        } finally {
            sessions.remove(id)
        }
    }

    /** Appelé par [InstallReceiver]. */
    internal fun onResult(sessionId: Int, status: Int, message: String?, confirm: Intent?) {
        val w = sessions[sessionId] ?: return
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                if (w.background || confirm == null) {
                    // En arrière-plan, on ne peut pas afficher la confirmation : on laisse la notification proposer l'installation
                    runCatching { context.packageManager.packageInstaller.abandonSession(sessionId) }
                    w.result.complete(if (confirm == null) Outcome.Failed("Android n'a pas pu demander la confirmation.") else Outcome.NeedsUser)
                    return
                }
                w.confirm = confirm
                val visible = ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
                val shown = visible && runCatching { context.startActivity(Intent(confirm).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess
                set(w.repo, if (shown) Task.Installing(confirmable = true) else Task.WaitingConfirmation)
            }
            PackageInstaller.STATUS_SUCCESS -> w.result.complete(Outcome.Success)
            PackageInstaller.STATUS_FAILURE_ABORTED -> w.result.complete(Outcome.Canceled)
            PackageInstaller.STATUS_FAILURE_CONFLICT -> w.result.complete(Outcome.Failed(
                "Android refuse : l'appli installée n'a pas la même signature. Désinstalle-la puis réinstalle-la depuis DomoTech."))
            PackageInstaller.STATUS_FAILURE_STORAGE -> w.result.complete(Outcome.Failed("Pas assez de place sur le téléphone."))
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> w.result.complete(Outcome.Failed("Cette appli n'est pas compatible avec ce téléphone."))
            else -> w.result.complete(Outcome.Failed(message?.takeIf { it.isNotBlank() } ?: "Installation impossible."))
        }
    }
}

/** Reçoit les résultats d'installation d'Android. */
class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        @Suppress("DEPRECATION")
        val confirm = if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
        else intent.getParcelableExtra(Intent.EXTRA_INTENT)
        (context.applicationContext as? app.entrepot.EntrepotApp)?.installer?.onResult(
            intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1),
            intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE),
            intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE),
            confirm,
        )
    }
}
