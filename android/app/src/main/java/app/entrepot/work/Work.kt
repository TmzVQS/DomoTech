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
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.entrepot.EntrepotApp
import app.entrepot.MainActivity
import app.entrepot.R
import app.entrepot.data.Schedule
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.launch

/** Envoi en arrière-plan : seulement sur un réseau non facturé (Wi-Fi). */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as EntrepotApp
        // Des photos à envoyer : notification de progression, pour qu'Android ne coupe pas un long envoi
        val progress = if (app.sync.photosLeft() > 0) runCatching {
            setForeground(foreground("Envoi des photos et vidéos…"))
            kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch {
                var shown = ""
                while (true) {
                    kotlinx.coroutines.delay(2000)
                    val what = app.sync.states.value.values.filterIsInstance<app.entrepot.data.ComputerState.Sending>().firstOrNull()?.what ?: continue
                    // Même texte (longue vidéo) : pas de notification refaite pour rien
                    if (what == shown) continue
                    shown = what
                    runCatching { setForeground(foreground("Envoi : $what")) }
                }
            }
        }.getOrNull() else null
        // Nouvelle photo (envoi immédiat demandé) : sans attendre le réglage « quand envoyer »
        // Sinon, envoi automatique selon ce réglage (dès que possible, toutes les X h…)
        val r = try { if (tags.contains(PHOTO_TAG)) app.sync.run() else app.sync.runAuto() } finally { progress?.cancel() }
        // Calendrimoi vient de s'ouvrir ou de sauvegarder : rendez-vous ajoutés sur l'ordinateur, même sans rien à envoyer
        if (tags.contains(NOW) && !r.reached) runCatching { app.sync.relayCalendars() }
        Alerts.checkSilence(applicationContext)
        // Après le réveil de la nuit : on prévoit déjà celui du lendemain
        if (tags.contains(WAKE_TAG)) scheduleWakes(applicationContext)
        // Envoi « tout de suite » qui n'a pas abouti (ordinateur endormi) : WorkManager réessaiera
        val retry = tags.contains(NOW) && app.store.schedule.mode == Schedule.Mode.ASAP &&
            app.sync.pending().isNotEmpty() && !r.reached && runAttemptCount < 6
        return if (retry) Result.retry() else Result.success()
    }

    private fun foreground(text: String): androidx.work.ForegroundInfo {
        val nm = applicationContext.getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel(CHANNEL_SENDING, "Envois en cours", NotificationManager.IMPORTANCE_LOW))
        val n = NotificationCompat.Builder(applicationContext, CHANNEL_SENDING).setSmallIcon(R.drawable.ic_notif)
            .setContentTitle("DomoTech").setContentText(text).setOngoing(true).setSilent(true)
            .setContentIntent(PendingIntent.getActivity(applicationContext, 0, Intent(applicationContext, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE))
            .build()
        return if (android.os.Build.VERSION.SDK_INT >= 29) androidx.work.ForegroundInfo(42, n, android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        else androidx.work.ForegroundInfo(42, n)
    }

    companion object {
        private const val CHANNEL_SENDING = "envois"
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
            WorkManager.getInstance(context).cancelAllWorkByTag(WAKE_TAG)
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

        /** Envoi prévu juste après le réveil quotidien de chaque ordinateur (annulé s'il n'y en a plus). */
        fun scheduleWakes(context: Context) {
            val wm = WorkManager.getInstance(context)
            val store = (context.applicationContext as EntrepotApp).store
            wm.cancelUniqueWork(WAKE) // ancien nom (1.0.x)
            val now = java.time.LocalDateTime.now()
            for (c in store.computers.value) {
                val name = "$WAKE-${c.fingerprint.take(16)}"
                val delay = store.wake(c.fingerprint)?.let { delayUntil(it, now) }
                if (delay == null) { wm.cancelUniqueWork(name); continue }
                wm.enqueueUniqueWork(name, ExistingWorkPolicy.REPLACE,
                    OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(WAKE_TAG)
                        .setInitialDelay(delay, TimeUnit.MILLISECONDS).build())
            }
        }

        const val PHOTO_TAG = "nouvelle-photo"

        /**
         * Programme un envoi à la place de celui qui attend ; un envoi déjà en cours n'est jamais coupé
         * (une photo prise pendant l'envoi d'une longue vidéo la ferait repartir de zéro) : le nouveau le suit.
         */
        private fun enqueue(context: Context, name: String, work: androidx.work.OneTimeWorkRequest) {
            val wm = WorkManager.getInstance(context)
            kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.IO).launch {
                val states = runCatching { wm.getWorkInfosForUniqueWork(name).get().map { it.state } }.getOrDefault(emptyList())
                if (WorkInfo.State.RUNNING !in states) wm.enqueueUniqueWork(name, ExistingWorkPolicy.REPLACE, work)
                else if (WorkInfo.State.BLOCKED !in states) wm.enqueueUniqueWork(name, ExistingWorkPolicy.APPEND_OR_REPLACE, work)
            }
        }

        /** Bouton « Envoyer les photos maintenant » : tout de suite (sur le Wi-Fi), même appli fermée ensuite. */
        fun photosNow(context: Context) {
            enqueue(context, "envoi-photos", OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(PHOTO_TAG)
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.MINUTES).build())
        }

        /** Nouvelle photo : envoi dès que possible sur le Wi-Fi (après 2 min, pour grouper une rafale). */
        fun photos(context: Context) {
            enqueue(context, "envoi-photos", OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(PHOTO_TAG).setInitialDelay(2, TimeUnit.MINUTES)
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.MINUTES).build())
        }

        /** Envoi dès que possible (signal d'une appli, retour sur le Wi-Fi). */
        fun now(context: Context) {
            enqueue(context, NOW, OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(wifi).addTag(NOW)
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.MINUTES).build())
        }
    }
}

/**
 * Signal envoyé par Moni-vie, MeloDyx, NutriFood ou Calendrimoi juste après leur sauvegarde (Calendrimoi aussi à
 * son ouverture, pour recevoir les rendez-vous ajoutés sur l'ordinateur) :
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
        if ((context.applicationContext as EntrepotApp).store.computers.value.isNotEmpty()) SyncWorker.schedule(context)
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
        val computers = store.autoComputers()
        if (computers.isEmpty() || store.schedule.mode == Schedule.Mode.MANUAL) return
        val now = System.currentTimeMillis()
        val day = 24 * 3600_000L
        // Une fois par jour : on laisse un jour de plus avant de s'inquiéter
        val quiet = if (store.schedule.mode == Schedule.Mode.DAILY) 2 * day else day
        val sp = context.getSharedPreferences("alertes", Context.MODE_PRIVATE)
        val lastContact = computers.maxOf { store.lastContact(it.fingerprint) }
        if (app.sync.pending().isEmpty() || now - lastContact < quiet || now - sp.getLong("derniere", 0) < day) return
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notif)
            .setContentTitle(if (computers.size == 1) "${computers[0].name} n'a rien reçu depuis hier" else "Tes ordinateurs n'ont rien reçu depuis hier")
            .setContentText("Il dort ou il est éteint ? Les sauvegardes partiront dès qu'il sera allumé.")
            .setContentIntent(open).setAutoCancel(true).build()
        NotificationManagerCompat.from(context).notify(1, n)
        sp.edit().putLong("derniere", now).apply()
    }
}

/**
 * Surveille la galerie : Android le réveille quand une photo ou une vidéo est ajoutée, même appli
 * fermée (sans rien faire tourner en attendant). Il programme alors l'envoi des photos.
 */
class PhotoWatch(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val store = (applicationContext as EntrepotApp).store
        if (store.photosOn && store.photosInstant && triggeredContentUris.isNotEmpty()) SyncWorker.photos(applicationContext)
        // La surveillance ne sert qu'une fois : la suivante s'ajoute après celle-ci (la remplacer l'annulerait en plein travail)
        start(applicationContext, ExistingWorkPolicy.APPEND_OR_REPLACE)
        return Result.success()
    }

    companion object {
        private const val NAME = "galerie"

        /** (Re)lance la surveillance, ou l'arrête si l'envoi immédiat des photos est coupé. */
        fun watch(context: Context) = start(context, ExistingWorkPolicy.REPLACE)

        /**
         * Au démarrage de l'appli : surveillance déjà en place gardée. C'est souvent elle qui vient de réveiller
         * l'appli pour une nouvelle photo : la remplacer ici l'annulait avant qu'elle ne programme l'envoi.
         */
        fun keep(context: Context) = start(context, ExistingWorkPolicy.KEEP)

        private fun start(context: Context, policy: ExistingWorkPolicy) {
            val store = (context.applicationContext as EntrepotApp).store
            val wm = WorkManager.getInstance(context)
            if (!store.photosOn || !store.photosInstant) { wm.cancelUniqueWork(NAME); return }
            val c = Constraints.Builder()
                .addContentUriTrigger(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true)
                .addContentUriTrigger(android.provider.MediaStore.Video.Media.EXTERNAL_CONTENT_URI, true)
                .setTriggerContentUpdateDelay(java.time.Duration.ofSeconds(30))
                .setTriggerContentMaxDelay(java.time.Duration.ofMinutes(2))
                .build()
            wm.enqueueUniqueWork(NAME, policy, OneTimeWorkRequestBuilder<PhotoWatch>().setConstraints(c).build())
        }
    }
}
