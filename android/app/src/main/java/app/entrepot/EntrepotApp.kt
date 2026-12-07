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

    override fun onCreate() {
        super.onCreate()
        Alerts.createChannel(this)
        if (store.computer.value != null) SyncWorker.schedule(this)
        app.entrepot.work.PhotoWatch.watch(this)
    }
}
