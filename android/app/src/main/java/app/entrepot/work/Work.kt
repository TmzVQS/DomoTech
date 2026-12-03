package app.entrepot.work

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.entrepot.EntrepotApp
import app.entrepot.MainActivity
import app.entrepot.R
import java.util.concurrent.TimeUnit

/** Envoi en arrière-plan : seulement sur un réseau non facturé (Wi-Fi). */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as EntrepotApp
        val r = app.sync.run()
        Alerts.checkSilence(applicationContext)
        // Après le réveil de la nuit : on prévoit déjà celui du lendemain
        if (tags.contains(WAKE_TAG)) scheduleWake(applicationContext, app.store.wake)
        // Envoi « tout de suite » qui n'a pas abouti (ordinateur endormi) : WorkManager réessaiera
        return if (tags.contains(NOW) && app.sync.pending().isNotEmpty() && !r.reached && runAttemptCount < 6) Result.retry() else Result.success()
    }

    companion object {
        private const val PERIODIC = "envoi-horaire"
        const val NOW = "envoi-maintenant"
        private val wifi = Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).build()

        /** Vérification toutes les heures : aucune connexion s'il n'y a rien de neuf. */
        fun schedule(context: Context) {
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.KEEP,
                PeriodicWorkRequestBuilder<SyncWorker>(1, TimeUnit.HOURS).setConstraints(wifi).build())
        }

        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(PERIODIC)
            WorkManager.getInstance(context).cancelUniqueWork(WAKE)
        }

        private const val WAKE = "envoi-apres-reveil"
        const val WAKE_TAG = "apres-reveil"

        /** Délai jusqu'à 5 minutes après la prochaine heure de réveil « HH:MM » de l'ordinateur. */
        fun delayUntil(wake: String, now: java.time.LocalDateTime): Long? {
            val t = runCatching { java.time.LocalTime.parse(wake) }.getOrNull() ?: return null
            var next = now.toLocalDate().atTime(t).plusMinutes(5)
            if (!next.isAfter(now)) next = next.plusDays(1)
            return java.time.Duration.between(now, next).toMillis()
        }

        /** Envoi prévu juste après le réveil quotidien de l'ordinateur (ou annulé s'il n'y en a plus). */
        fun scheduleWake(context: Context, wake: String?) {
            val wm = WorkManager.getInstance(context)
            val delay = wake?.let { delayUntil(it, java.time.LocalDateTime.now()) }
            if (delay == null) { wm.cancelUniqueWork(WAKE); return }
            wm.enqueueUniqueWork(WAKE, ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(WAKE_TAG)
                    .setInitialDelay(delay, TimeUnit.MILLISECONDS).build())
        }

        /** Envoi dès que possible (signal d'une appli, retour sur le Wi-Fi). */
        fun now(context: Context) {
            WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(NOW)
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.MINUTES).build())
        }
    }
}

/**
 * Signal envoyé par Moni-vie, MeloDyx ou NutriFood juste après leur sauvegarde :
 * `sendBroadcast(Intent("app.entrepot.SAUVEGARDE_PRETE").setPackage("app.entrepot"))`.
 */
class ReadyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == ACTION) SyncWorker.now(context)
    }

    companion object {
        const val ACTION = "app.entrepot.SAUVEGARDE_PRETE"
    }
}

/** Relance la vérification après un redémarrage du téléphone. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        if ((context.applicationContext as EntrepotApp).store.computer.value != null) SyncWorker.schedule(context)
    }
}

object Alerts {
    private const val CHANNEL = "silence"

    fun createChannel(context: Context) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Ordinateur injoignable", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Prévient quand l'ordinateur n'a rien reçu depuis plus d'un jour"
            })
    }

    /** Une sauvegarde attend depuis plus d'un jour : notification discrète, une fois par jour au plus. */
    fun checkSilence(context: Context) {
        val app = context.applicationContext as EntrepotApp
        val store = app.store
        val computer = store.computer.value ?: return
        val now = System.currentTimeMillis()
        val day = 24 * 3600_000L
        val sp = context.getSharedPreferences("alertes", Context.MODE_PRIVATE)
        if (app.sync.pending().isEmpty() || now - store.lastContact < day || now - sp.getLong("derniere", 0) < day) return
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notif)
            .setContentTitle("${computer.name} n'a rien reçu depuis hier")
            .setContentText("Il dort ou il est éteint ? Les sauvegardes partiront dès qu'il sera allumé.")
            .setContentIntent(open).setAutoCancel(true).build()
        NotificationManagerCompat.from(context).notify(1, n)
        sp.edit().putLong("derniere", now).apply()
    }
}
