package app.entrepot.apps.work

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.entrepot.EntrepotApp
import app.entrepot.MainActivity
import app.entrepot.R
import app.entrepot.apps.data.Installed
import app.entrepot.apps.data.Installer
import app.entrepot.apps.data.Status
import app.entrepot.apps.data.Versions
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll

/**
 * Vérification en arrière-plan (environ deux fois par jour) : installe en Wi-Fi les mises à jour
 * qu'Android accepte sans confirmation, et signale les autres par une notification.
 */
class UpdateWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {

    override suspend fun doWork(): Result {
        val app = applicationContext as EntrepotApp
        if (!app.prefs.autoCheck.value) return Result.success()
        val list = try { app.catalog.refresh(app.prefs.owners.value).apps } catch (_: Throwable) { return if (runAttemptCount < 3) Result.retry() else Result.success() }
        app.prefs.setLastCheck(System.currentTimeMillis())
        val updates = list.filter { a -> Versions.status(Installed.info(app, a.packageName)?.version, a.version) == Status.UPDATE }
            .sortedBy { it.packageName == app.packageName }
        val remaining = updates.toMutableList()
        val installed = ArrayList<String>()
        if (app.prefs.autoInstall.value && unmetered(app)) {
            val (self, others) = updates.partition { it.packageName == app.packageName }
            suspend fun run(list: List<app.entrepot.apps.data.RemoteApp>) = kotlinx.coroutines.coroutineScope {
                list.map { a -> async { a to app.installer.installInBackground(a) } }.awaitAll()
            }
            for ((a, outcome) in run(others) + run(self)) {
                if (outcome == Installer.Outcome.Success) {
                    remaining -= a; installed += (Installed.label(app, a.packageName) ?: a.name) + " " + a.version
                }
            }
        }
        if (installed.isNotEmpty()) notify(app, ID_DONE, if (installed.size == 1) "${installed[0]} installée" else "${installed.size} applis mises à jour",
            installed.joinToString(", "))
        // Une notification seulement pour les nouvelles versions (pas de rappel pour la même)
        val keys = remaining.map { "${it.repo}@${it.version}" }.toSet()
        if (remaining.isEmpty()) NotificationManagerCompat.from(app).cancel(ID_AVAILABLE)
        else if (!app.prefs.notified.containsAll(keys)) {
            val names = remaining.map { (Installed.label(app, it.packageName) ?: it.name) + " " + it.version }
            notify(app, ID_AVAILABLE, if (remaining.size == 1) "Mise à jour disponible" else "${remaining.size} mises à jour disponibles",
                names.joinToString(", "))
        }
        app.prefs.notified = keys
        return Result.success()
    }

    companion object {
        private const val NAME = "check"
        private const val CHANNEL = "updates"
        private const val ID_AVAILABLE = 1
        private const val ID_DONE = 2

        /** Programme (ou arrête) la vérification régulière selon le réglage. */
        fun schedule(context: Context, enabled: Boolean) {
            val wm = WorkManager.getInstance(context)
            if (!enabled) { wm.cancelUniqueWork(NAME); return }
            val req = PeriodicWorkRequestBuilder<UpdateWorker>(12, TimeUnit.HOURS, 2, TimeUnit.HOURS)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).setRequiresBatteryNotLow(true).build())
                .build()
            wm.enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.KEEP, req)
        }

        private fun unmetered(context: Context): Boolean {
            val cm = context.getSystemService(ConnectivityManager::class.java) ?: return false
            val caps = cm.getNetworkCapabilities(cm.activeNetwork) ?: return false
            return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
        }

        private fun notify(context: Context, id: Int, title: String, text: String) {
            if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) return
            val nm = context.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Mises à jour", NotificationManager.IMPORTANCE_DEFAULT))
            val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val n = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_notif)
                .setContentTitle(title).setContentText(text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setContentIntent(open).setAutoCancel(true)
                .build()
            NotificationManagerCompat.from(context).notify(id, n)
        }
    }
}
