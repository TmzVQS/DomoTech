package app.entrepot.ui

import app.entrepot.apps.ui.AppsScreen
import app.entrepot.apps.ui.AppsSettings
import app.entrepot.apps.ui.MainViewModel as AppsViewModel
import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.CloudDone
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.CloudSync
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Insights
import androidx.compose.material.icons.rounded.MonitorHeart
import androidx.compose.material.icons.rounded.Hiking
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Restaurant
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.WifiOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import app.entrepot.data.Schedule
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.MedicalServices
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material3.Switch
import androidx.compose.material3.RadioButton
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.entrepot.BuildConfig
import app.entrepot.EntrepotApp
import app.entrepot.data.Computer
import app.entrepot.data.ComputerState
import app.entrepot.data.Source
import app.entrepot.update.Updater
import app.entrepot.work.SyncWorker
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private fun ago(t: Long): String =
    if (System.currentTimeMillis() - t < 60_000) "à l'instant"
    else DateUtils.getRelativeTimeSpanString(t, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString().replaceFirstChar { it.lowercase() }

private fun bytes(b: Long): String = if (b >= 1L shl 30) "%.0f Go".format(b / (1L shl 30).toDouble()) else "%.0f Mo".format(b / (1L shl 20).toDouble())

/** « 03:00 » → « 3 h » */
private fun hour(wake: String): String = wake.substringBefore(':').trimStart('0').ifEmpty { "0" } + " h" +
    wake.substringAfter(':', "00").let { if (it == "00") "" else " $it" }

private fun Color.lum(): Float = 0.2126f * red + 0.7152f * green + 0.0722f * blue

@Composable
private fun good() = if (MaterialTheme.colorScheme.background.lum() < 0.5f) Palette.goodDark else Palette.good

@Composable
private fun warn() = if (MaterialTheme.colorScheme.background.lum() < 0.5f) Palette.warnDark else Palette.warn

internal fun Source.icon(): ImageVector = when (this) {
    Source.MONIVIE -> Icons.Rounded.MonitorHeart
    Source.MONISPORT -> Icons.Rounded.Hiking
    Source.MELODYX -> Icons.Rounded.MusicNote
    Source.NUTRIFOOD -> Icons.Rounded.Restaurant
    Source.MEDIFICHE -> Icons.Rounded.MedicalServices
    Source.CALENDRIMOI -> Icons.Rounded.CalendarMonth
}

/** Icône, couleur, titre et explication d'un état de l'ordinateur. */
private data class Look(val icon: ImageVector, val color: Color, val title: String, val detail: String)

@Composable
private fun look(s: ComputerState, name: String, lastContact: Long): Look {
    val c = MaterialTheme.colorScheme
    return when (s) {
        ComputerState.Unknown -> Look(Icons.Rounded.Search, c.onSurfaceVariant, "Recherche de l'ordinateur…", name)
        is ComputerState.Online -> Look(Icons.Rounded.CloudDone, good(), "En ligne", s.freeBytes?.let { "$name · ${bytes(it)} libres" } ?: name)
        is ComputerState.Sending -> Look(Icons.Rounded.CloudSync, c.primary, "Envoi en cours", s.what)
        ComputerState.Asleep -> Look(Icons.Rounded.Bedtime, c.primary, "En veille", "$name dort : les sauvegardes partiront à son réveil.")
        is ComputerState.Unreachable -> Look(Icons.Rounded.CloudOff, c.onSurfaceVariant, "Injoignable",
            "$name est en veille, éteint ou sur un autre réseau." + (s.lastSeen?.let { " Vu ${ago(it)}." } ?: ""))
        ComputerState.NoWifi -> Look(Icons.Rounded.WifiOff, c.onSurfaceVariant, "Pas sur le Wi-Fi",
            "Les envois se font seulement sur le Wi-Fi de la maison." + if (lastContact > 0) " Dernier contact ${ago(lastContact)}." else "")
        is ComputerState.Error -> Look(Icons.Rounded.ErrorOutline, c.error, "Problème", s.message)
    }
}

@Composable
private fun rememberScanner(onResult: (String?) -> Unit) = rememberLauncherForActivityResult(ScanContract()) { r -> onResult(r.contents) }

private fun scanOptions() = ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Vise le QR code affiché par DomoTech sur l'ordinateur")
    .setBeepEnabled(false).setOrientationLocked(false)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Bar(title: String, onBack: (() -> Unit)? = null, actions: @Composable () -> Unit = {}) {
    TopAppBar(
        title = { Text(title, fontWeight = FontWeight.SemiBold) },
        navigationIcon = { if (onBack != null) IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Retour") } },
        actions = { actions() },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
    )
}

// ---------------------------------------------------------------------- Accueil

@Composable
fun HomeScreen(app: EntrepotApp, onSettings: () -> Unit, onJournal: () -> Unit) {
    val store = app.store
    val computers by store.computers.collectAsStateWithLifecycle()
    val states by app.sync.states.collectAsStateWithLifecycle()
    val revision by store.revision.collectAsStateWithLifecycle()
    val update by app.updater.state.collectAsStateWithLifecycle()
    val c = MaterialTheme.colorScheme
    val manual by app.sync.manual.collectAsStateWithLifecycle()
    val sending = manual.sending
    val result = manual.result
    var choose by remember { mutableStateOf(false) }
    fun send(fp: String?) = app.sync.sendNow(fp)
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { app.sync.forgetManual() } }
    // État des ordinateurs rafraîchi tant que cet écran est vraiment visible (pas appli en arrière-plan) :
    // toutes les 15 s s'ils répondent, de moins en moins souvent (1 min au plus) s'ils dorment
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    LaunchedEffect(owner) {
        owner.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            var wait = 15_000L
            while (true) {
                app.sync.check()
                val st = app.sync.states.value
                wait = if (store.computers.value.any { st[it.fingerprint].let { s -> s is ComputerState.Online || s is ComputerState.Sending } }) 15_000L
                    else (wait * 3 / 2).coerceAtMost(60_000L)
                delay(wait)
            }
        }
    }
    LaunchedEffect(Unit) { app.updater.checkIfDue() }
    if (computers.isEmpty()) return
    Column(Modifier.fillMaxSize()) {
        Bar("DomoTech") {
            IconButton(onClick = onJournal) { Icon(Icons.AutoMirrored.Rounded.ReceiptLong, "Journal") }
            IconButton(onClick = onSettings) { Icon(Icons.Rounded.Settings, "Réglages") }
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            if (update is Updater.State.Available) {
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.primaryContainer).clickable(onClick = onSettings).padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.SystemUpdate, null, tint = c.onPrimaryContainer)
                    Text("  Nouvelle version ${(update as Updater.State.Available).release.version} disponible", color = c.onPrimaryContainer,
                        fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                    Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = c.onPrimaryContainer)
                }
                Spacer(Modifier.height(12.dp))
            }
            Card {
                computers.forEachIndexed { i, pc ->
                    val fp = pc.fingerprint
                    val state = states[fp] ?: ComputerState.Unknown
                    val l = look(state, pc.name, store.lastContact(fp))
                    if (i > 0) HorizontalDivider(Modifier.padding(vertical = 12.dp), color = c.outlineVariant)
                    val big = computers.size == 1
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (state is ComputerState.Sending || state == ComputerState.Unknown) {
                            Box(Modifier.size(if (big) 52.dp else 40.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(if (big) 30.dp else 22.dp), strokeWidth = 3.dp) }
                        } else IconBadge(l.icon, l.color, if (big) 52 else 40)
                        Spacer(Modifier.width(14.dp))
                        Column(Modifier.weight(1f)) {
                            if (big) {
                                Text(l.title, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
                                Text(l.detail, fontSize = 14.sp, color = c.onSurfaceVariant)
                            } else {
                                Text(pc.name, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                                Text(l.title + (shortDetail(state)?.let { " · $it" } ?: "") + if (!store.auto(fp)) " · envois à la main" else "",
                                    fontSize = 13.5.sp, color = if (state is ComputerState.Error) c.error else c.onSurfaceVariant)
                            }
                        }
                    }
                    store.wake(fp)?.let { w ->
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 8.dp, start = if (big) 0.dp else 54.dp)) {
                            Icon(Icons.Rounded.Schedule, null, tint = c.onSurfaceVariant, modifier = Modifier.size(16.dp))
                            Text("  Réveil chaque nuit à ${hour(w)}", fontSize = 13.sp, color = c.onSurfaceVariant)
                        }
                    }
                    if (state is ComputerState.Error && state.repair) {
                        TextButton(onClick = onSettings, modifier = Modifier.padding(top = 4.dp)) { Text("Rejumeler dans Réglages") }
                    }
                }
            }
            Button(onClick = { if (computers.size > 1) choose = true else send(computers[0].fingerprint) },
                enabled = !sending, shape = RoundedCornerShape(14.dp), modifier = Modifier.fillMaxWidth().padding(top = 14.dp).height(54.dp)) {
                if (sending) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = c.onPrimary)
                else Text("Envoyer maintenant", fontSize = 16.sp, fontWeight = FontWeight.Medium)
            }
            result?.let { Text(it, fontSize = 13.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp, start = 4.dp)) }

            SectionTitle("Sauvegardes")
            Card {
                Source.entries.forEachIndexed { i, s ->
                    if (i > 0) HorizontalDivider(Modifier.padding(vertical = 12.dp), color = c.outlineVariant)
                    val folder = store.folder(s)
                    val listing = rememberFiles(store, s, folder, revision)
                    val files = listing?.files
                    val reading = folder != null && listing == null
                    val latest = files?.maxByOrNull { it.modified }
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().clickable(enabled = !reading && (folder == null || files == null), onClick = onSettings)) {
                        IconBadge(s.icon(), c.primary, 40)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(s.label, fontWeight = FontWeight.Medium, fontSize = 16.sp)
                            Text(when {
                                folder == null -> "Pas de dossier choisi"
                                reading -> "Lecture du dossier…"
                                files == null -> "Dossier inaccessible"
                                latest == null -> "Aucune sauvegarde dans le dossier"
                                else -> "Dernière sauvegarde ${ago(latest.modified)}"
                            }, fontSize = 13.5.sp, color = if (folder != null && files == null && !reading) c.error else c.onSurfaceVariant)
                        }
                        when {
                            reading -> {}
                            folder == null || files == null -> Chip("Choisir", c.primary)
                            latest == null -> Chip("Vide", c.onSurfaceVariant)
                            store.sentEverywhere(latest.key) -> Chip("Envoyée", good())
                            else -> Chip("En attente", warn())
                        }
                    }
                }
            }
            SectionTitle("Photos et vidéos")
            PhotosStatusCard(app, onSettings)
            Text(when (store.schedule.mode) {
                Schedule.Mode.ASAP -> "Les envois se font tout seuls sur le Wi-Fi, au plus tard dans l'heure qui suit une sauvegarde."
                Schedule.Mode.MANUAL -> "Les envois se font seulement quand tu appuies sur « Envoyer maintenant »."
                else -> "Envois automatiques : ${store.schedule.describe().replaceFirstChar { it.lowercase() }}, sur le Wi-Fi."
            } + " Rien ne part en 4G, et rien ne quitte la maison. À changer dans Réglages.",
                fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp, vertical = 16.dp))
        }
    }
    if (choose) AlertDialog(onDismissRequest = { choose = false }, title = { Text("Envoyer à…") },
        text = {
            Column {
                listOf<Pair<String?, String>>(null to "Tous les ordinateurs").plus(computers.map { it.fingerprint to it.name }).forEach { (fp, name) ->
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { choose = false; send(fp) }.padding(vertical = 14.dp, horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Icon(if (fp == null) Icons.Rounded.CloudSync else Icons.Rounded.Computer, null, tint = c.primary)
                        Text("  $name", fontSize = 16.sp)
                    }
                }
            }
        },
        confirmButton = {}, dismissButton = { TextButton(onClick = { choose = false }) { Text("Annuler") } })
}

/** Contenu d'un dossier ([files] null : dossier inaccessible). */
private class Listing(val files: List<app.entrepot.data.LocalFile>?)

/**
 * Sauvegardes d'un dossier, lues hors de l'écran (parcourir les sous-dossiers prend du temps et figeait
 * l'affichage), puis relues à chaque changement et à chaque retour dans l'appli. Null pendant la première lecture.
 */
@Composable
private fun rememberFiles(store: app.entrepot.data.Store, s: Source, folder: android.net.Uri?, revision: Int): Listing? {
    var back by remember { mutableIntStateOf(0) }
    androidx.lifecycle.compose.LifecycleStartEffect(Unit) { back++; onStopOrDispose { } }
    var out by remember(folder) { mutableStateOf<Listing?>(null) }
    LaunchedEffect(folder, revision, back) {
        if (folder != null) out = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Listing(store.files(s)) }
    }
    return out
}

/** Détail court d'un état (accueil avec plusieurs ordinateurs). */
private fun shortDetail(s: ComputerState): String? = when (s) {
    is ComputerState.Online -> s.freeBytes?.let { "${bytes(it)} libres" }
    is ComputerState.Sending -> s.what
    ComputerState.Asleep -> "recevra à son réveil"
    is ComputerState.Unreachable -> s.lastSeen?.let { "vu ${ago(it)}" }
    is ComputerState.Error -> s.message
    else -> null
}

// ---------------------------------------------------------------------- Premier lancement

@Composable
fun Onboarding(app: EntrepotApp, onDone: () -> Unit) {
    val store = app.store
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val computer by store.computer.collectAsStateWithLifecycle()
    var step by rememberSaveable { mutableStateOf(if (store.computer.value == null) 0 else 2) }
    var problem by remember { mutableStateOf<String?>(null) }
    var testing by remember { mutableStateOf(false) }
    var paste by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    // Jumelé par un lien entrepot:// pendant que cet écran est ouvert : étape suivante
    LaunchedEffect(computer) { if (computer != null && step == 0) step = 2 }

    fun accept(text: String?, pasted: Boolean = false) {
        if (text == null) return
        val pc = Computer.parse(text)
        if (pc == null) {
            problem = (if (pasted) "Ce lien n'est pas celui de DomoTech : il commence par « entrepot://jumeler ». " else "Ce QR code n'est pas celui de DomoTech. ") +
                "Ouvre DomoTech sur l'ordinateur, page « Jumeler un téléphone »."
            return
        }
        problem = null
        store.addComputer(pc)
        step = 1
        testing = true
        scope.launch {
            val s = app.sync.check(pc)
            testing = false
            when (s) {
                is ComputerState.Online, ComputerState.Asleep -> { store.log("Jumelé avec ${pc.name}"); step = 2 }
                ComputerState.NoWifi -> problem = "Le téléphone n'est pas sur le Wi-Fi. Connecte-le au même Wi-Fi que l'ordinateur, puis réessaie."
                is ComputerState.Error -> problem = s.message
                else -> problem = "L'ordinateur ne répond pas. Vérifie que DomoTech y est ouvert et que les deux sont sur le même Wi-Fi."
            }
        }
    }
    val scanner = rememberScanner { accept(it) }
    val notif = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { finish(app, onDone) }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 24.dp)) {
        Text("DomoTech", fontSize = 34.sp, fontWeight = FontWeight.Bold)
        Text("Les sauvegardes de Moni-vie, Moni-sport, MeloDyx et NutriFood partent toutes seules vers ton ordinateur, par le Wi-Fi de la maison.",
            fontSize = 15.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp, bottom = 22.dp))
        Card {
            StepTitle(1, "Jumeler l'ordinateur", done = step > 1)
            if (step <= 1) {
                Text("Sur l'ordinateur, ouvre DomoTech (Mac, Linux ou Windows), page « Jumeler un téléphone » : un QR code s'affiche.", fontSize = 15.sp)
                Button(onClick = { scanner.launch(scanOptions()) }, shape = RoundedCornerShape(14.dp), modifier = Modifier.fillMaxWidth().padding(top = 14.dp).height(54.dp)) {
                    Icon(Icons.Rounded.QrCodeScanner, null); Spacer(Modifier.width(8.dp)); Text("Scanner le QR code", fontSize = 16.sp)
                }
                if (testing) Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp); Text("  Connexion à ${computer?.name ?: "l'ordinateur"}…")
                }
                problem?.let {
                    Text(it, color = c.error, modifier = Modifier.padding(top = 12.dp))
                    if (computer != null && step == 1) TextButton(onClick = { accept(computer!!.toUri()) }) { Text("Réessayer") }
                }
                TextButton(onClick = { paste = true }, modifier = Modifier.padding(top = 4.dp)) { Text("Pas de caméra ? Coller le lien") }
            } else {
                Text("Jumelé avec ${computer?.name}", color = good(), fontWeight = FontWeight.Medium)
            }
        }
        Spacer(Modifier.height(14.dp))
        Card {
            StepTitle(2, "Choisir les dossiers", done = false)
            Text("Indique où chaque appli range ses sauvegardes. DomoTech les lit seulement, il ne les modifie jamais." +
                if (step < 2) " Pas encore d'ordinateur ? Tu peux déjà le faire : l'onglet Statistiques marche sans lui." else "",
                fontSize = 15.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(bottom = 6.dp))
            Source.entries.forEachIndexed { i, s ->
                if (i > 0) HorizontalDivider(color = c.outlineVariant)
                FolderRow(app, s)
            }
        }
        if (step >= 2) {
            Button(onClick = {
                if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
                    notif.launch(Manifest.permission.POST_NOTIFICATIONS)
                else finish(app, onDone)
            }, shape = RoundedCornerShape(14.dp), modifier = Modifier.fillMaxWidth().padding(top = 18.dp).height(54.dp)) { Text("Terminer", fontSize = 16.sp) }
            Text("Une appli que tu n'utilises pas peut rester sans dossier. Tout se change ensuite dans Réglages.",
                fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 10.dp, start = 4.dp))
        }
    }
    if (paste) PasteDialog(onDismiss = { paste = false }) { paste = false; accept(it, pasted = true) }
}

private fun finish(app: EntrepotApp, onDone: () -> Unit) {
    app.store.onboarded = true
    SyncWorker.schedule(app)
    SyncWorker.now(app)
    onDone()
}

/** Le lien du QR code, pour le jumelage sans caméra (et les tests). */
fun Computer.toUri(): String = "entrepot://jumeler?n=${Uri.encode(name)}&h=${Uri.encode(host)}" + (ip?.let { "&ip=$it" } ?: "") +
    "&p=$port&t=${Uri.encode(token)}&fp=$fingerprint" + (mac?.let { "&mac=${Uri.encode(it)}" } ?: "")

@Composable
private fun PasteDialog(onDismiss: () -> Unit, onOk: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(onDismissRequest = onDismiss, title = { Text("Coller le lien") },
        text = {
            Column {
                Text("Sur l'ordinateur, page « Jumeler un téléphone », touche « Copier le lien », puis colle-le ici.", fontSize = 14.sp)
                OutlinedTextField(text, { text = it }, placeholder = { Text("entrepot://jumeler?…") }, modifier = Modifier.fillMaxWidth().padding(top = 10.dp))
            }
        },
        confirmButton = { TextButton(onClick = { onOk(text) }, enabled = text.isNotBlank()) { Text("Jumeler") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } })
}

@Composable
private fun StepTitle(n: Int, title: String, done: Boolean) {
    val c = MaterialTheme.colorScheme
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 10.dp)) {
        Box(Modifier.size(28.dp).clip(CircleShape).background(if (done) good() else c.primary), contentAlignment = Alignment.Center) {
            Text(if (done) "✓" else "$n", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
        }
        Spacer(Modifier.width(10.dp))
        Text(title, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** Choix du dossier d'une appli, avec ce qu'on y a trouvé. */
@Composable
internal fun FolderRow(app: EntrepotApp, s: Source) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val revision by store.revision.collectAsStateWithLifecycle()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) runCatching { store.setFolder(s, uri) }.onFailure { store.log("${s.label} : dossier refusé (${it.message})", error = true) }
    }
    val folder = remember(revision) { store.folder(s) }
    val listing = rememberFiles(store, s, folder, revision)
    val files = listing?.files
    Column(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBadge(s.icon(), c.primary, 38)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(s.label, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                Text(if (folder == null) "Dans ${s.where}" else store.folderLabel(folder), fontSize = 13.sp, color = c.onSurfaceVariant)
            }
            OutlinedButton(onClick = { pick.launch(folder) }, shape = RoundedCornerShape(12.dp)) {
                Icon(Icons.Rounded.Folder, null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp)); Text(if (folder == null) "Choisir" else "Changer")
            }
        }
        val (text, color) = when {
            folder == null -> "Fichiers attendus : ${s.example}" to c.onSurfaceVariant
            listing == null -> "Lecture du dossier…" to c.onSurfaceVariant
            files == null -> "Dossier inaccessible : choisis-le à nouveau." to c.error
            files.isEmpty() -> "Aucune sauvegarde ${s.label} ici (fichiers comme ${s.example}). Vérifie le dossier, ou lance une sauvegarde dans ${s.label}." to warn()
            else -> "${files.size} sauvegarde${if (files.size > 1) "s" else ""} trouvée${if (files.size > 1) "s" else ""}" to good()
        }
        Text(text, fontSize = 13.5.sp, color = color, modifier = Modifier.padding(start = 50.dp, top = 6.dp))
        val computers by store.computers.collectAsStateWithLifecycle()
        val writable = remember(revision, folder) { folder != null && store.canTidy(s) }
        if (folder != null && files != null && writable && computers.isNotEmpty() && s.dated) {
            val scope = rememberCoroutineScope()
            var busy by remember { mutableStateOf(false) }
            var result by remember { mutableStateOf<String?>(null) }
            TextButton(enabled = !busy, modifier = Modifier.padding(start = 38.dp), onClick = {
                busy = true; result = null
                scope.launch {
                    result = try {
                        val n = app.sync.recover(s)
                        if (n == 0) "Rien ne manque : les sauvegardes récentes sont déjà sur le téléphone."
                        else "$n sauvegarde${if (n > 1) "s" else ""} récupérée${if (n > 1) "s" else ""} depuis l'ordinateur."
                    } catch (e: java.io.IOException) { e.message ?: "L'ordinateur ne répond pas." }
                    busy = false
                }
            }) { Text(if (busy) "Récupération…" else "Récupérer depuis l'ordinateur") }
            result?.let { Text(it, fontSize = 12.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(start = 50.dp)) }
        }
        if (folder != null && files != null && !remember(revision, folder) { store.canTidy(s) })
            Text("Touche « Changer » et choisis à nouveau ce dossier : DomoTech pourra alors ranger les sauvegardes égarées (par année, mois et semaine).",
                fontSize = 12.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(start = 50.dp, top = 4.dp))
    }
}

// ---------------------------------------------------------------------- Réglages

@Composable
fun SettingsScreen(app: EntrepotApp, onBack: () -> Unit) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val computers by store.computers.collectAsStateWithLifecycle()
    val revision by store.revision.collectAsStateWithLifecycle()
    val update by app.updater.state.collectAsStateWithLifecycle()
    var forget by remember { mutableStateOf<Computer?>(null) }
    var renaming by remember { mutableStateOf<Computer?>(null) }
    var newName by remember { mutableStateOf("") }
    var message by remember { mutableStateOf<String?>(null) }
    var paste by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    fun add(text: String?, pasted: Boolean = false) {
        val pc = text?.let { Computer.parse(it) }
        if (text != null && pc == null) message = if (pasted) "Ce lien n'est pas celui de DomoTech (il commence par « entrepot://jumeler »)." else "Ce QR code n'est pas celui de DomoTech."
        if (pc != null) {
            val known = store.byFingerprint(pc.fingerprint) != null
            store.addComputer(pc)
            store.log(if (known) "Rejumelé avec ${pc.name}" else "Jumelé avec ${pc.name}")
            message = if (known) "${pc.name} rejumelé" else "${pc.name} ajouté"
            if (!store.onboarded) store.onboarded = true
            SyncWorker.schedule(app)
            scope.launch { app.sync.check(pc); SyncWorker.now(app) }
        }
    }
    val scanner = rememberScanner { add(it) }
    @Suppress("UNUSED_EXPRESSION") revision
    // Réglages en sous-menus : une liste courte, chaque partie sur son propre écran (moins de défilement)
    var section by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf<String?>(null) }
    androidx.activity.compose.BackHandler(section != null) { section = null }
    if (section == "applis") {
        AppsSettings(androidx.lifecycle.viewmodel.compose.viewModel<AppsViewModel>()) { section = null }
        return
    }
    val titles = mapOf("ordis" to if (computers.size > 1) "Ordinateurs" else "Ordinateur", "quand" to "Quand envoyer",
        "dossiers" to "Dossiers des sauvegardes", "photos" to "Photos et vidéos", "majs" to "Mises à jour de DomoTech", "apropos" to "À propos")
    Column(Modifier.fillMaxSize()) {
        Bar(section?.let { titles[it] } ?: "Réglages", { if (section != null) section = null else onBack() })
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            if (section == null) {
                Spacer(Modifier.height(8.dp))
                Card {
                    SettingsEntry(Icons.Rounded.Computer, titles.getValue("ordis"), computers.joinToString(", ") { it.name }.ifBlank { "Aucun jumelé" }) { section = "ordis" }
                    SettingsEntry(Icons.Rounded.Schedule, "Quand envoyer", store.schedule.label()) { section = "quand" }
                    SettingsEntry(Icons.Rounded.Folder, "Dossiers des sauvegardes", "Où DomoTech trouve les sauvegardes de chaque appli") { section = "dossiers" }
                    SettingsEntry(Icons.Rounded.PhotoLibrary, "Photos et vidéos", if (store.photosOn) "Envoyées, chiffrées" else "Pas envoyées") { section = "photos" }
                }
                Spacer(Modifier.height(12.dp))
                Card {
                    SettingsEntry(Icons.Rounded.Apps, "Applis", "Comptes suivis, mises à jour automatiques") { section = "applis" }
                    SettingsEntry(Icons.Rounded.SystemUpdate, "Mises à jour de DomoTech", "Version ${BuildConfig.VERSION_NAME}") { section = "majs" }
                    SettingsEntry(Icons.Rounded.Info, "À propos", null) { section = "apropos" }
                }
            }
            if (section == "ordis") Card {
                computers.forEachIndexed { i, pc ->
                    val fp = pc.fingerprint
                    if (i > 0) HorizontalDivider(Modifier.padding(vertical = 14.dp), color = c.outlineVariant)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconBadge(Icons.Rounded.Computer, c.primary, 40)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(pc.name, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f, fill = false))
                                IconButton(onClick = { renaming = pc; newName = pc.name }, modifier = Modifier.size(36.dp)) {
                                    Icon(Icons.Rounded.Edit, "Renommer", tint = c.onSurfaceVariant, modifier = Modifier.size(18.dp))
                                }
                            }
                            Text("Adresse ${store.lastIp(fp) ?: pc.ip ?: pc.host}, port ${pc.port}", fontSize = 13.sp, color = c.onSurfaceVariant)
                        }
                    }
                    Text("Empreinte de sécurité ${fp.take(16)}…", fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp))
                    store.wake(fp)?.let { Text("Se réveille chaque nuit à ${hour(it)} pour recevoir", fontSize = 13.sp, color = c.onSurfaceVariant) }
                    if (computers.size > 1) {
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 8.dp)) {
                            Column(Modifier.weight(1f)) {
                                Text("Envois automatiques", fontSize = 15.sp)
                                Text(if (store.auto(fp)) "Reçoit les sauvegardes toutes seules" else "Seulement quand tu le choisis dans « Envoyer maintenant »",
                                    fontSize = 12.5.sp, color = c.onSurfaceVariant)
                            }
                            Switch(checked = store.auto(fp), onCheckedChange = { store.setAuto(fp, it) })
                        }
                    }
                    Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { scanner.launch(scanOptions()) }, shape = RoundedCornerShape(12.dp)) { Text("Rejumeler") }
                        TextButton(onClick = { forget = pc }) { Text("Oublier", color = c.error) }
                    }
                }
                HorizontalDivider(Modifier.padding(vertical = 14.dp), color = c.outlineVariant)
                Button(onClick = { scanner.launch(scanOptions()) }, shape = RoundedCornerShape(12.dp), modifier = Modifier.fillMaxWidth()) {
                    Icon(Icons.Rounded.QrCodeScanner, null); Spacer(Modifier.width(8.dp)); Text("Ajouter un ordinateur")
                }
                TextButton(onClick = { paste = true }) { Text("Pas de caméra ? Coller le lien") }
                Text("Un autre Mac, un PC… Ouvre DomoTech dessus, page « Jumeler un téléphone », et scanne son QR code. " +
                    "Un PC qui démarre sous Windows et sous Linux compte pour deux : jumelle chacun des deux.",
                    fontSize = 13.sp, color = c.onSurfaceVariant)
                message?.let { Text(it, color = c.primary, modifier = Modifier.padding(top = 6.dp)) }
            }
            if (section == "quand") ScheduleCard(app)
            if (section == "dossiers") Card {
                Source.entries.forEachIndexed { i, s ->
                    if (i > 0) HorizontalDivider(color = c.outlineVariant)
                    FolderRow(app, s)
                }
            }
            if (section == "photos") PhotosCard(app)
            if (section == "majs") Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Version ${BuildConfig.VERSION_NAME}", fontWeight = FontWeight.Medium)
                        Text(when (val u = update) {
                            Updater.State.UpToDate -> "DomoTech est à jour."
                            Updater.State.Checking -> "Recherche…"
                            is Updater.State.Error -> "Vérification impossible : ${u.message}"
                            is Updater.State.Available -> u.note ?: "Version ${u.release.version} disponible"
                            is Updater.State.Downloading -> "Téléchargement de la version ${u.release.version} : ${(u.progress * 100).toInt()} %"
                            Updater.State.Installing -> "Installation… confirme dans la fenêtre d'Android si elle s'affiche."
                            else -> "Depuis les versions publiées sur GitHub"
                        }, fontSize = 13.5.sp, color = c.onSurfaceVariant)
                    }
                    when (val u = update) {
                        Updater.State.Checking, Updater.State.Installing -> CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
                        is Updater.State.Downloading -> {}
                        is Updater.State.Available -> Button(onClick = { scope.launch { app.updater.downloadAndInstall(u.release) } }, shape = RoundedCornerShape(12.dp)) { Text("Installer") }
                        else -> TextButton(onClick = { scope.launch { app.updater.check() } }) { Text("Rechercher") }
                    }
                }
                (update as? Updater.State.Downloading)?.let { d -> LinearProgressIndicator({ d.progress }, Modifier.fillMaxWidth().padding(top = 10.dp)) }
                (update as? Updater.State.Available)?.release?.notes?.takeIf { it.isNotBlank() }?.let {
                    Text("Ce qu'apporte la mise à jour", fontSize = 13.sp, color = c.primary, modifier = Modifier.padding(top = 10.dp))
                    Text(readableNotes(it), fontSize = 14.sp)
                }
            }
            if (section == "apropos") Card {
                Text("Rien ne sort de la maison : les fichiers vont directement du téléphone à l'ordinateur jumelé, chiffrés, sans compte ni cloud. " +
                    "DomoTech lit les sauvegardes, il ne les modifie jamais ; il range seulement celles qui sont égarées (par appli, année, mois et semaine).", fontSize = 14.sp)
            }
            Spacer(Modifier.height(28.dp))
        }
    }
    forget?.let { pc ->
        val last = computers.size == 1
        AlertDialog(onDismissRequest = { forget = null }, title = { Text("Oublier ${pc.name} ?") },
            text = { Text(if (last) "Plus rien ne sera envoyé tant que tu n'auras pas jumelé un ordinateur." else "Il ne recevra plus rien. Les sauvegardes déjà reçues y restent.") },
            confirmButton = {
                TextButton(onClick = {
                    forget = null
                    store.removeComputer(pc.fingerprint)
                    store.log("${pc.name} oublié")
                    if (last) {
                        SyncWorker.cancel(app)
                        store.onboarded = false
                    } else SyncWorker.scheduleWakes(app)
                }) { Text("Oublier", color = c.error) }
            },
            dismissButton = { TextButton(onClick = { forget = null }) { Text("Annuler") } })
    }
    if (paste) PasteDialog(onDismiss = { paste = false }) { paste = false; add(it, pasted = true) }
    renaming?.let { pc ->
        AlertDialog(onDismissRequest = { renaming = null }, title = { Text("Renommer l'ordinateur") },
            text = {
                Column {
                    Text("Le nom affiché sur ce téléphone (par exemple « PC du salon »).", fontSize = 14.sp, color = c.onSurfaceVariant)
                    OutlinedTextField(newName, { newName = it }, singleLine = true, modifier = Modifier.fillMaxWidth().padding(top = 10.dp))
                }
            },
            confirmButton = { TextButton(onClick = { store.renameComputer(pc.fingerprint, newName); renaming = null }, enabled = newName.isNotBlank()) { Text("Renommer") } },
            dismissButton = { TextButton(onClick = { renaming = null }) { Text("Annuler") } })
    }
}

/** Réglage « quand envoyer » : dès que possible, toutes les X heures, une fois par jour, à la main. */
@Composable
private fun ScheduleCard(app: EntrepotApp) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val revision by store.revision.collectAsStateWithLifecycle()
    val sch = remember(revision) { store.schedule }
    fun set(v: Schedule) { store.schedule = v; store.lastAutoRun = 0 }
    Card {
        Schedule.Mode.entries.forEachIndexed { i, m ->
            if (i > 0) HorizontalDivider(color = c.outlineVariant)
            Row(Modifier.fillMaxWidth().clickable { set(sch.copy(mode = m)) }.padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                RadioButton(selected = sch.mode == m, onClick = { set(sch.copy(mode = m)) })
                Column(Modifier.weight(1f).padding(start = 6.dp)) {
                    Text(when (m) {
                        Schedule.Mode.ASAP -> "Dès qu'une sauvegarde est prête"
                        Schedule.Mode.EVERY -> "Toutes les X heures"
                        Schedule.Mode.DAILY -> "Une fois par jour, à partir d'une heure"
                        Schedule.Mode.MANUAL -> "Seulement à la main"
                    }, fontSize = 15.5.sp, fontWeight = if (sch.mode == m) FontWeight.Medium else FontWeight.Normal)
                    Text(when (m) {
                        Schedule.Mode.ASAP -> "Conseillé : rien ne se perd si le téléphone casse."
                        Schedule.Mode.EVERY -> "Regroupe les envois."
                        Schedule.Mode.DAILY -> "Dès que possible après l'heure choisie, une seule fois par jour."
                        Schedule.Mode.MANUAL -> "Avec le bouton « Envoyer maintenant » de l'accueil."
                    }, fontSize = 12.5.sp, color = c.onSurfaceVariant)
                }
            }
            if (sch.mode == m && m == Schedule.Mode.EVERY) Choices(listOf(1, 3, 6, 12), sch.everyHours, { if (it == 1) "1 h" else "$it h" }) { set(sch.copy(everyHours = it)) }
            if (sch.mode == m && m == Schedule.Mode.DAILY) Choices(listOf(0, 3, 6, 9, 12, 15, 18, 20, 22), sch.fromHour, { "$it h" }) { set(sch.copy(fromHour = it)) }
        }
        Text("Les envois se font seulement sur le Wi-Fi. « Envoyer maintenant » marche toujours, quel que soit ce réglage.",
            fontSize = 12.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
    }
}

/** Petites pastilles de choix (heures). */
@Composable
private fun Choices(values: List<Int>, selected: Int, label: (Int) -> String, onPick: (Int) -> Unit) {
    val c = MaterialTheme.colorScheme
    FlowRow(Modifier.fillMaxWidth().padding(start = 48.dp, bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        values.forEach { v ->
            val on = v == selected
            Text(label(v), fontSize = 14.sp, color = if (on) c.onPrimary else c.onSurface, fontWeight = if (on) FontWeight.Medium else FontWeight.Normal,
                modifier = Modifier.clip(RoundedCornerShape(50)).background(if (on) c.primary else c.surfaceContainerHighest)
                    .clickable { onPick(v) }.padding(horizontal = 14.dp, vertical = 7.dp))
        }
    }
}

// ---------------------------------------------------------------------- Journal

@Composable
fun JournalScreen(app: EntrepotApp, onBack: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val revision by app.store.revision.collectAsStateWithLifecycle()
    val events = remember(revision) { app.store.events() }
    Column(Modifier.fillMaxSize()) {
        Bar("Journal", onBack)
        if (events.isEmpty()) Text("Rien pour l'instant.", color = c.onSurfaceVariant, modifier = Modifier.padding(20.dp))
        LazyColumn(Modifier.padding(horizontal = 16.dp)) {
            items(events) { e ->
                Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.Top) {
                    Icon(if (e.error) Icons.Rounded.ErrorOutline else Icons.Rounded.CheckCircle, null,
                        tint = if (e.error) c.error else good(), modifier = Modifier.size(20.dp).padding(top = 2.dp))
                    Spacer(Modifier.width(12.dp))
                    Column {
                        Text(e.text, fontSize = 15.sp)
                        Text(DateUtils.formatDateTime(app, e.time, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME), fontSize = 12.5.sp, color = c.onSurfaceVariant)
                    }
                }
                HorizontalDivider(color = c.outlineVariant)
            }
        }
    }
}

/**
 * Notes de version lisibles sur le téléphone : sans la liste des fichiers à télécharger (pour
 * l'ordinateur), sans les « ** » du format GitHub, et seulement les 4 dernières versions.
 */
internal fun readableNotes(notes: String): String {
    val versions = notes.split(Regex("(?m)^(?=Version \\d)")).filter { it.isNotBlank() }
    val kept = versions.take(4).joinToString("\n") { v ->
        v.substringBefore("**À télécharger**").replace("**", "").replace(Regex("(?m)^- "), "• ").trim() + "\n"
    }.trim()
    val more = versions.size - 4
    return if (more > 0) "$kept\n\n… et $more version${if (more > 1) "s" else ""} plus ancienne${if (more > 1) "s" else ""}." else kept
}

/** Une entrée du menu des réglages : icône, titre, résumé, flèche. */
@Composable
private fun SettingsEntry(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, summary: String?, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable(onClick = onClick).padding(vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        IconBadge(icon, c.primary, 38)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 16.sp, fontWeight = FontWeight.Medium)
            if (summary != null) Text(summary, fontSize = 13.sp, color = c.onSurfaceVariant, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = c.onSurfaceVariant)
    }
}
