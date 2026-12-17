package app.entrepot.apps.ui

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.entrepot.EntrepotApp
import app.entrepot.apps.data.Accounts
import app.entrepot.apps.data.Installed
import app.entrepot.apps.data.Installer
import app.entrepot.apps.data.RemoteApp
import app.entrepot.apps.data.Status
import app.entrepot.apps.data.Versions
import app.entrepot.apps.data.friendly
import app.entrepot.apps.work.UpdateWorker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/** Une ligne de la liste : l'appli publiée, ce qui est installé, et ce qui est en cours. */
data class Row(
    val app: RemoteApp,
    val label: String,
    val installed: Installed.Info?,
    val status: Status,
    val task: Installer.Task?,
)

class MainViewModel(application: Application) : AndroidViewModel(application) {
    val app = application as EntrepotApp
    val prefs = app.prefs
    private val installer = app.installer

    private val _refreshing = MutableStateFlow(false)
    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    /** Dernière vérification impossible (la liste affichée est alors celle d'avant). */
    val error: StateFlow<String?> = _error.asStateFlow()

    private val _settings = MutableStateFlow(false)
    val settingsOpen: StateFlow<Boolean> = _settings.asStateFlow()
    fun openSettings(open: Boolean) { _settings.value = open }

    val messages = installer.messages

    /** Versions installées : relues seulement quand le catalogue ou les applis changent, pas à chaque progrès d'un téléchargement. */
    private val base = combine(app.catalog.apps, app.packagesChanged) { apps, _ ->
        // Dépôt n'est plus proposé : DomoTech le remplace
        apps.filter { it.packageName != "app.depot" }.map { a ->
            val info = Installed.info(app, a.packageName)
            Row(a, Installed.label(app, a.packageName) ?: a.name, info, Versions.status(info?.version, a.version), null)
        }
    }

    val rows: StateFlow<List<Row>?> = combine(base, installer.tasks, _refreshing) { list, tasks, refreshing ->
        if (list.isEmpty() && (refreshing || prefs.lastCheck.value == 0L)) null
        else list.map { r -> tasks[r.app.repo]?.let { r.copy(task = it) } ?: r }
    }.flowOn(Dispatchers.Default).stateIn(viewModelScope, SharingStarted.Eagerly, null)

    private var lastForced = 0L

    /**
     * À chaque ouverture (appli restée en mémoire comprise) : vérification si la dernière date de plus de 2 minutes.
     * Complète au plus une fois par heure (GitHub n'accepte que 60 demandes par heure, et elle en coûte une par appli) ;
     * entre deux, seules les applis qui ont reçu un envoi sont relues.
     */
    fun onOpened() {
        val now = System.currentTimeMillis()
        if (now - prefs.lastCheck.value in 0..2 * 60_000L) return
        val full = now - lastForced !in 0..3_600_000L
        if (full) lastForced = now
        refresh(force = full)
    }

    private val _notices = kotlinx.coroutines.flow.MutableSharedFlow<String>(extraBufferCapacity = 4)
    /** Messages de l'écran (vérification trop rapprochée…). */
    val notices: kotlinx.coroutines.flow.SharedFlow<String> = _notices

    private val _nextAllowed = MutableStateFlow(0L)
    /** Heure à partir de laquelle une nouvelle vérification à la main est permise. */
    val nextAllowed: StateFlow<Long> = _nextAllowed.asStateFlow()

    /** Vérification demandée à la main (bouton, tirer vers le bas) : espacée selon le réglage. */
    fun refreshByHand() {
        val left = _nextAllowed.value - System.currentTimeMillis()
        if (left > 0) { _notices.tryEmit("Attends encore ${(left + 999) / 1000} s avant de vérifier à nouveau."); return }
        refresh(force = true)
    }

    fun refresh(force: Boolean = false) {
        if (_refreshing.value) return
        _refreshing.value = true
        viewModelScope.launch {
            try {
                val r = app.catalog.refresh(prefs.owners.value, force)
                prefs.setLastCheck(System.currentTimeMillis())
                _error.value = r.problems.takeIf { it.isNotEmpty() }?.joinToString("\n", prefix = "Compte non lu — ")
            } catch (t: Throwable) {
                _error.value = friendly(t)
            } finally {
                _nextAllowed.value = System.currentTimeMillis() + prefs.cooldown.value * 1000L
                _refreshing.value = false
            }
        }
    }

    fun install(rows: List<Row>) = installer.enqueue(rows.map { it.app })
    fun cancel(row: Row) = installer.cancel(row.app.repo)
    fun showConfirmation(row: Row) = installer.showConfirmation(row.app.repo)

    fun open(row: Row) {
        val i = row.app.packageName?.let { app.packageManager.getLaunchIntentForPackage(it) } ?: return
        app.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    fun uninstall(row: Row) {
        val pkg = row.app.packageName ?: return
        @Suppress("DEPRECATION")
        app.startActivity(Intent(Intent.ACTION_UNINSTALL_PACKAGE, Uri.parse("package:$pkg")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    fun openPage(url: String) {
        runCatching { app.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }

    /** Android doit autoriser DomoTech à installer des applis (demandé une fois). */
    fun canInstall(): Boolean = app.packageManager.canRequestPackageInstalls()

    fun openInstallPermission() {
        app.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    /** Ajoute un compte suivi ; renvoie un message d'erreur si le nom n'est pas valable. */
    fun addOwner(input: String): String? {
        val name = Accounts.normalize(input) ?: return "Nom de compte GitHub non valable."
        if (prefs.owners.value.any { it.equals(name, true) }) return "« $name » est déjà suivi."
        prefs.setOwners(Accounts.add(prefs.owners.value, name))
        refresh()
        return null
    }

    fun removeOwner(name: String) {
        prefs.setOwners(prefs.owners.value.filterNot { it == name })
        app.catalog.forget(name)
        // Ses applis disparaissent de la liste tout de suite (celles installées restent sur le téléphone)
        refresh()
    }

    fun setAutoCheck(v: Boolean) { prefs.setAutoCheck(v); UpdateWorker.schedule(app, v) }
}
