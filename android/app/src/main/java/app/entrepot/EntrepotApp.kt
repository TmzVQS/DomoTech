package app.entrepot

import android.app.Application
import app.entrepot.data.Store
import app.entrepot.work.Alerts
import app.entrepot.work.Sync
import app.entrepot.work.SyncWorker

class EntrepotApp : Application() {
    val store by lazy { Store(this) }
    val sync by lazy { Sync(this) }
    val updater by lazy { app.entrepot.update.Updater(this) }
    val localStats by lazy { app.entrepot.stats.LocalStats(this, store) }
    val secret by lazy { app.entrepot.data.Secret(this) }

    // Onglet « Apps » (anciennement l'appli Dépôt) : catalogue, installation, mises à jour
    val prefs by lazy { app.entrepot.apps.data.Prefs(this) }
    val catalog by lazy { app.entrepot.apps.data.Catalog(this) }
    val installer by lazy { app.entrepot.apps.data.Installer(this, catalog) { prefs.downloads.value } }
    private val _packagesChanged = kotlinx.coroutines.flow.MutableStateFlow(0)
    /** Change à chaque appli installée, mise à jour ou désinstallée : l'écran relit les versions. */
    val packagesChanged: kotlinx.coroutines.flow.StateFlow<Int> = _packagesChanged

    override fun onCreate() {
        super.onCreate()
        androidx.core.content.ContextCompat.registerReceiver(this, object : android.content.BroadcastReceiver() {
            override fun onReceive(c: android.content.Context, i: android.content.Intent) { _packagesChanged.value++ }
        }, android.content.IntentFilter().apply {
            addAction(android.content.Intent.ACTION_PACKAGE_ADDED); addAction(android.content.Intent.ACTION_PACKAGE_REPLACED)
            addAction(android.content.Intent.ACTION_PACKAGE_REMOVED); addDataScheme("package")
        }, androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED)
        app.entrepot.apps.work.UpdateWorker.schedule(this, prefs.autoCheck.value)
        Alerts.createChannel(this)
        if (store.computer.value != null) SyncWorker.schedule(this)
        app.entrepot.work.PhotoWatch.watch(this)
    }
}
