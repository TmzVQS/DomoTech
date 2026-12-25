package app.entrepot.ui

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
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
import androidx.lifecycle.repeatOnLifecycle
import app.entrepot.BuildConfig
import app.entrepot.EntrepotApp
import app.entrepot.data.Computer
import app.entrepot.data.ComputerState
import app.entrepot.data.Schedule
import app.entrepot.data.Source
import app.entrepot.update.Updater
import app.entrepot.work.SyncWorker
import app.entrepot.net.Addresses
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

@Composable private fun good() = Tone.good()

@Composable private fun warn() = Tone.warn()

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
        ComputerState.Unknown -> Look(Icons.Rounded.Search, Tone.gray(), "Recherche de l'ordinateur…", name)
        is ComputerState.Online -> Look(Icons.Rounded.CloudDone, good(), "En ligne", s.freeBytes?.let { "$name · ${bytes(it)} libres" } ?: name)
        is ComputerState.Sending -> Look(Icons.Rounded.CloudSync, c.primary, "Envoi en cours", s.what)
        ComputerState.Asleep -> Look(Icons.Rounded.Bedtime, c.primary, "En veille", "$name dort : les sauvegardes partiront à son réveil.")
        is ComputerState.Unreachable -> Look(Icons.Rounded.CloudOff, Tone.gray(), "Injoignable",
            "$name est en veille, éteint ou sur un autre réseau." + (s.lastSeen?.let { " Vu ${ago(it)}." } ?: ""))
        ComputerState.NoWifi -> Look(Icons.Rounded.WifiOff, Tone.gray(), "Pas sur le Wi-Fi",
            "Les envois se font seulement sur le Wi-Fi de la maison." + if (lastContact > 0) " Dernier contact ${ago(lastContact)}." else "")
        is ComputerState.Error -> Look(Icons.Rounded.ErrorOutline, c.error, "Problème", s.message)
    }
}

@Composable
private fun rememberScanner(onResult: (String?) -> Unit) = rememberLauncherForActivityResult(ScanContract()) { r -> onResult(r.contents) }

private fun scanOptions() = ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Vise le QR code affiché par DomoTech sur l'ordinateur")
    .setBeepEnabled(false).setOrientationLocked(false)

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
    TitledScroll("Envois", actions = {
        IconButton(onClick = onJournal) { Icon(Icons.AutoMirrored.Rounded.ReceiptLong, "Journal") }
        IconButton(onClick = onSettings) { Icon(Icons.Rounded.Settings, "Réglages") }
    }) {
        (update as? Updater.State.Available)?.let { u ->
            MenuCard { MenuRow(Icons.Rounded.SystemUpdate, Tone.blue(), "Nouvelle version ${u.release.version}", "Disponible pour DomoTech", onClick = onSettings) }
            Spacer(Modifier.height(12.dp))
        }
        val big = computers.size == 1
        MenuCard(inset = 74.dp) {
            computers.forEach { pc ->
                val fp = pc.fingerprint
                val state = states[fp] ?: ComputerState.Unknown
                val l = look(state, pc.name, store.lastContact(fp))
                Column(Modifier.fillMaxWidth().padding(16.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (state is ComputerState.Sending || state == ComputerState.Unknown) {
                            Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(28.dp), strokeWidth = 3.dp) }
                        } else IconBadge(l.icon, l.color, 44.dp)
                        Spacer(Modifier.width(14.dp))
                        Column(Modifier.weight(1f)) {
                            if (big) {
                                Text(l.title, fontSize = 20.sp, lineHeight = 25.sp, fontWeight = FontWeight.Bold)
                                Text(l.detail, fontSize = 15.sp, lineHeight = 20.sp, color = c.onSurfaceVariant)
                            } else {
                                Text(pc.name, fontWeight = FontWeight.SemiBold)
                                Small(l.title + (shortDetail(state)?.let { " · $it" } ?: "") + if (!store.auto(fp)) " · envois à la main" else "",
                                    color = if (state is ComputerState.Error) c.error else c.onSurfaceVariant)
                            }
                            store.wake(fp)?.let { w ->
                                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 4.dp)) {
                                    Icon(Icons.Rounded.Schedule, null, tint = c.onSurfaceVariant, modifier = Modifier.size(15.dp))
                                    Small("Réveil chaque nuit à ${hour(w)}", Modifier.padding(start = 6.dp))
                                }
                            }
                        }
                    }
                    if (state is ComputerState.Error && state.repair) {
                        TextButton(onClick = onSettings, modifier = Modifier.padding(top = 10.dp, start = 58.dp)) { Text("Rejumeler dans Réglages") }
                    }
                }
            }
        }
        Button(onClick = { if (computers.size > 1) choose = true else send(computers[0].fingerprint) },
            enabled = !sending, modifier = Modifier.fillMaxWidth().padding(top = 12.dp).heightIn(min = 54.dp)) {
            if (sending) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.5.dp, color = c.onPrimary)
            else Text("Envoyer maintenant")
        }
        result?.let { Footnote(it) }

        SectionLabel("Sauvegardes")
        MenuCard {
            Source.entries.forEach { s ->
                val folder = store.folder(s)
                val listing = rememberFiles(store, s, folder, revision)
                val files = listing?.files
                val reading = folder != null && listing == null
                val latest = files?.maxByOrNull { it.modified }
                val toChoose = !reading && (folder == null || files == null)
                CardRow(if (toChoose) Modifier.clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onSettings) else Modifier) {
                    IconBadge(s.icon(), s.tint())
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text(s.label)
                        Small(when {
                            folder == null -> "Pas de dossier choisi"
                            reading -> "Lecture du dossier…"
                            files == null -> "Dossier inaccessible"
                            latest == null -> "Aucune sauvegarde dans le dossier"
                            else -> "Dernière sauvegarde ${ago(latest.modified)}"
                        }, color = if (folder != null && files == null && !reading) c.error else c.onSurfaceVariant)
                    }
                    Spacer(Modifier.width(8.dp))
                    when {
                        reading -> {}
                        folder == null || files == null -> { Text("Choisir", fontSize = 15.sp, lineHeight = 20.sp, color = c.onSurfaceVariant); Spacer(Modifier.width(2.dp)); Chevron() }
                        latest == null -> Tag("Vide", c.onSurfaceVariant)
                        store.sentEverywhere(latest.key) -> Tag("Envoyée", good())
                        else -> Tag("En attente", warn())
                    }
                }
            }
        }
        SectionLabel("Photos et vidéos")
        PhotosStatusCard(app, onSettings)
        Footnote(when (store.schedule.mode) {
            Schedule.Mode.ASAP -> "Les envois se font tout seuls sur le Wi-Fi, au plus tard dans l'heure qui suit une sauvegarde."
            Schedule.Mode.MANUAL -> "Les envois se font seulement quand tu appuies sur « Envoyer maintenant »."
            else -> "Envois automatiques : ${store.schedule.describe().replaceFirstChar { it.lowercase() }}, sur le Wi-Fi."
        } + " Rien ne part en 4G, et rien ne quitte la maison. À changer dans Réglages.")
    }
    if (choose) AlertDialog(onDismissRequest = { choose = false }, title = { Text("Envoyer à…") }, text = {
        MenuCard {
            listOf<Pair<String?, String>>(null to "Tous les ordinateurs").plus(computers.map { it.fingerprint to it.name }).forEach { (fp, name) ->
                MenuRow(if (fp == null) Icons.Rounded.CloudSync else Icons.Rounded.Computer, if (fp == null) Tone.blue() else Tone.gray(), name) { choose = false; send(fp) }
            }
        }
    })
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
fun Onboarding(app: EntrepotApp, onSettings: () -> Unit, onDone: () -> Unit) {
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
    LaunchedEffect(computer) { if (computer == null) step = 0 else if (step == 0) step = 2 }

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

    // Réglages dès maintenant : apparence, mises à jour de DomoTech et à propos ne demandent pas d'ordinateur
    TitledScroll("DomoTech", actions = { IconButton(onClick = onSettings) { Icon(Icons.Rounded.Settings, "Réglages") } }) {
        Text("Les sauvegardes de Moni-vie, Moni-sport, MeloDyx, NutriFood, Medifiche et Calendrimoi partent toutes seules vers ton ordinateur, par le Wi-Fi de la maison.",
            color = c.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp, end = 4.dp, bottom = 16.dp))
        Card {
            StepTitle(1, "Jumeler l'ordinateur", done = step > 1)
            if (step <= 1) {
                Text("Sur l'ordinateur, ouvre DomoTech (Mac, Linux ou Windows), page « Jumeler un téléphone » : un QR code s'affiche.", fontSize = 15.sp, lineHeight = 21.sp)
                Button(onClick = { scanner.launch(scanOptions()) }, modifier = Modifier.fillMaxWidth().padding(top = 14.dp).heightIn(min = 52.dp)) {
                    Icon(Icons.Rounded.QrCodeScanner, null, Modifier.size(22.dp)); Spacer(Modifier.width(8.dp)); Text("Scanner le QR code")
                }
                if (testing) Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp); Spacer(Modifier.width(10.dp))
                    Text("Connexion à ${computer?.name ?: "l'ordinateur"}…", fontSize = 15.sp, lineHeight = 21.sp)
                }
                problem?.let {
                    Text(it, color = c.error, fontSize = 15.sp, lineHeight = 21.sp, modifier = Modifier.padding(top = 12.dp))
                    if (computer != null && step == 1) TextButton(onClick = { accept(computer!!.toUri()) }, modifier = Modifier.padding(top = 8.dp)) { Text("Réessayer") }
                }
                TextButton(onClick = { paste = true }, modifier = Modifier.padding(top = 10.dp).align(Alignment.CenterHorizontally)) { Text("Pas de caméra ? Coller le lien") }
            } else {
                Text("Jumelé avec ${computer?.name}", color = good(), fontWeight = FontWeight.Medium)
            }
        }
        Spacer(Modifier.height(12.dp))
        MenuCard {
            Column(Modifier.fillMaxWidth().padding(16.dp)) {
                StepTitle(2, "Choisir les dossiers", done = false)
                Text("Indique où chaque appli range ses sauvegardes. DomoTech les lit seulement, il ne les modifie jamais." +
                    if (step < 2) " Pas encore d'ordinateur ? Tu peux déjà le faire : l'onglet Statistiques marche sans lui." else "",
                    fontSize = 15.sp, lineHeight = 21.sp, color = c.onSurfaceVariant)
            }
            Source.entries.forEach { s -> FolderRow(app, s) }
        }
        if (step >= 2) {
            Button(onClick = {
                if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
                    notif.launch(Manifest.permission.POST_NOTIFICATIONS)
                else finish(app, onDone)
            }, modifier = Modifier.fillMaxWidth().padding(top = 16.dp).heightIn(min = 54.dp)) { Text("Terminer") }
            Footnote("Une appli que tu n'utilises pas peut rester sans dossier. Tout se change ensuite dans Réglages.")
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
                Text("Sur l'ordinateur, page « Jumeler un téléphone », touche « Copier le lien », puis colle-le ici.", fontSize = 15.sp, lineHeight = 21.sp)
                OutlinedTextField(text, { text = it }, placeholder = { Text("entrepot://jumeler?…") }, modifier = Modifier.fillMaxWidth().padding(top = 12.dp))
            }
        },
        confirmButton = { Button(onClick = { onOk(text) }, enabled = text.isNotBlank()) { Text("Jumeler") } })
}

@Composable
private fun StepTitle(n: Int, title: String, done: Boolean) {
    val c = MaterialTheme.colorScheme
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 10.dp)) {
        Box(Modifier.size(28.dp).clip(CircleShape).background(if (done) good() else c.primary), contentAlignment = Alignment.Center) {
            if (done) Icon(Icons.Rounded.Check, "Fait", Modifier.size(18.dp), tint = c.background)
            else Text("$n", color = c.onPrimary, fontWeight = FontWeight.Bold, fontSize = 15.sp, lineHeight = 19.sp)
        }
        Spacer(Modifier.width(10.dp))
        Text(title, fontSize = 20.sp, lineHeight = 25.sp, fontWeight = FontWeight.Bold)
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
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 11.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBadge(s.icon(), s.tint())
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(s.label)
                Small(if (folder == null) "Dans ${s.where}" else store.folderLabel(folder))
            }
            Spacer(Modifier.width(8.dp))
            TextButton(onClick = { pick.launch(folder) }) { Text(if (folder == null) "Choisir" else "Changer") }
        }
        val (text, color) = when {
            folder == null -> "Fichiers attendus : ${s.example}" to c.onSurfaceVariant
            listing == null -> "Lecture du dossier…" to c.onSurfaceVariant
            files == null -> "Dossier inaccessible : choisis-le à nouveau." to c.error
            files.isEmpty() -> "Aucune sauvegarde ${s.label} ici (fichiers comme ${s.example}). Vérifie le dossier, ou lance une sauvegarde dans ${s.label}." to warn()
            else -> "${files.size} sauvegarde${if (files.size > 1) "s" else ""} trouvée${if (files.size > 1) "s" else ""}" to good()
        }
        Small(text, Modifier.padding(start = 48.dp, top = 4.dp), color)
        val computers by store.computers.collectAsStateWithLifecycle()
        val writable = remember(revision, folder) { folder != null && store.canTidy(s) }
        if (folder != null && files != null && writable && computers.isNotEmpty() && s.dated) {
            val scope = rememberCoroutineScope()
            var busy by remember { mutableStateOf(false) }
            var result by remember { mutableStateOf<String?>(null) }
            TextButton(enabled = !busy, modifier = Modifier.padding(start = 48.dp, top = 8.dp), onClick = {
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
            result?.let { Small(it, Modifier.padding(start = 48.dp, top = 6.dp)) }
        }
        if (folder != null && files != null && !remember(revision, folder) { store.canTidy(s) })
            Small("Touche « Changer » et choisis à nouveau ce dossier : DomoTech pourra alors ranger les sauvegardes égarées (par année, mois et semaine).",
                Modifier.padding(start = 48.dp, top = 4.dp))
    }
}

// ---------------------------------------------------------------------- Réglages

@Composable
fun SettingsScreen(app: EntrepotApp, section: String?, onOpen: (String) -> Unit, onBack: () -> Unit) {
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
    val titles = mapOf("ordis" to if (computers.size > 1) "Ordinateurs" else "Ordinateur", "quand" to "Quand envoyer",
        "dossiers" to "Dossiers des sauvegardes", "photos" to "Photos et vidéos", "majs" to "Mises à jour de DomoTech", "apropos" to "À propos")
    SubScreen(section?.let { titles[it] } ?: "Réglages", onBack) {
        if (section == null) {
            MenuCard {
                MenuRow(Icons.Rounded.Computer, Tone.blue(), titles.getValue("ordis"), computers.joinToString(", ") { it.name }.ifBlank { "Aucun jumelé" }) { onOpen("ordis") }
                MenuRow(Icons.Rounded.Schedule, Tone.orange(), "Quand envoyer", store.schedule.label()) { onOpen("quand") }
                MenuRow(Icons.Rounded.Folder, Tone.teal(), "Dossiers des sauvegardes", "Où DomoTech trouve les sauvegardes de chaque appli") { onOpen("dossiers") }
                MenuRow(Icons.Rounded.PhotoLibrary, Tone.berry(), "Photos et vidéos", if (store.photosOn) "Envoyées, chiffrées" else "Pas envoyées") { onOpen("photos") }
            }
            GroupLabel("Apparence")
            val theme by store.theme.collectAsStateWithLifecycle()
            Segmented(listOf("systeme" to "Système", "clair" to "Clair", "sombre" to "Sombre"), theme) { store.setTheme(it) }
            Spacer(Modifier.height(22.dp))
            MenuCard {
                MenuRow(Icons.Rounded.Apps, Tone.violet(), "Applis", "Comptes suivis, mises à jour automatiques") { onOpen("applis") }
                MenuRow(Icons.Rounded.SystemUpdate, Tone.green(), "Mises à jour de DomoTech", "Version ${BuildConfig.VERSION_NAME}") { onOpen("majs") }
                MenuRow(Icons.Rounded.Info, Tone.gray(), "À propos") { onOpen("apropos") }
            }
        }
        if (section == "ordis") {
            computers.forEach { pc ->
                val fp = pc.fingerprint
                MenuCard(Modifier.padding(bottom = 12.dp), inset = 16.dp) {
                    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 6.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        IconBadge(Icons.Rounded.Computer, Tone.blue(), 40.dp)
                        Spacer(Modifier.width(14.dp))
                        Column(Modifier.weight(1f)) {
                            Text(pc.name, fontWeight = FontWeight.SemiBold)
                            Small("Adresse ${Addresses.usable(listOf(store.lastIp(fp), pc.ip, pc.host)).firstOrNull() ?: pc.host}, port ${store.lastPort(fp) ?: pc.port}")
                            Small("Empreinte de sécurité ${fp.take(16)}…")
                            store.wake(fp)?.let { Small("Se réveille chaque nuit à ${hour(it)} pour recevoir") }
                        }
                        MoreMenu(listOf(
                            MenuItem("Renommer", Icons.Rounded.Edit) { renaming = pc; newName = pc.name },
                            MenuItem("Rejumeler", Icons.Rounded.QrCodeScanner) { scanner.launch(scanOptions()) },
                            MenuItem("Oublier", Icons.Rounded.Delete, danger = true) { forget = pc },
                        ), "Actions pour ${pc.name}")
                    }
                    if (computers.size > 1) SwitchRow("Envois automatiques",
                        if (store.auto(fp)) "Reçoit les sauvegardes toutes seules" else "Seulement quand tu le choisis dans « Envoyer maintenant »", store.auto(fp)) { store.setAuto(fp, it) }
                }
            }
            Button(onClick = { scanner.launch(scanOptions()) }, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)) {
                Icon(Icons.Rounded.QrCodeScanner, null, Modifier.size(22.dp)); Spacer(Modifier.width(8.dp)); Text("Ajouter un ordinateur")
            }
            TextButton(onClick = { paste = true }, modifier = Modifier.padding(top = 10.dp).align(Alignment.CenterHorizontally)) { Text("Pas de caméra ? Coller le lien") }
            message?.let { Text(it, color = c.primary, fontWeight = FontWeight.Medium, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 10.dp)) }
            Footnote("Un autre Mac, un PC… Ouvre DomoTech dessus, page « Jumeler un téléphone », et scanne son QR code. " +
                "Un PC qui démarre sous Windows et sous Linux compte pour deux : jumelle chacun des deux.")
        }
        if (section == "quand") ScheduleCard(app)
        if (section == "dossiers") MenuCard { Source.entries.forEach { s -> FolderRow(app, s) } }
        if (section == "photos") PhotosCard(app)
        if (section == "majs") {
            Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconBadge(Icons.Rounded.SystemUpdate, Tone.green(), 40.dp)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Version ${BuildConfig.VERSION_NAME}", fontWeight = FontWeight.SemiBold)
                        Small(when (val u = update) {
                            Updater.State.UpToDate -> "DomoTech est à jour."
                            Updater.State.Checking -> "Recherche…"
                            is Updater.State.Error -> "Vérification impossible : ${u.message}"
                            is Updater.State.Available -> u.note ?: "Version ${u.release.version} disponible"
                            is Updater.State.Downloading -> "Téléchargement de la version ${u.release.version} : ${(u.progress * 100).toInt()} %"
                            Updater.State.Installing -> "Installation… confirme dans la fenêtre d'Android si elle s'affiche."
                            else -> "Depuis les versions publiées sur GitHub"
                        })
                    }
                    if (update == Updater.State.Checking || update == Updater.State.Installing) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
                }
                (update as? Updater.State.Downloading)?.let { d -> ColorBar(d.progress, c.primary, Modifier.padding(top = 14.dp)) }
                when (val u = update) {
                    Updater.State.Checking, Updater.State.Installing, is Updater.State.Downloading -> {}
                    is Updater.State.Available -> Button(onClick = { scope.launch { app.updater.downloadAndInstall(u.release) } }, modifier = Modifier.fillMaxWidth().padding(top = 14.dp)) { Text("Installer") }
                    else -> OutlinedButton(onClick = { scope.launch { app.updater.check() } }, modifier = Modifier.fillMaxWidth().padding(top = 14.dp)) { Text("Rechercher") }
                }
            }
            (update as? Updater.State.Available)?.release?.notes?.takeIf { it.isNotBlank() }?.let {
                GroupLabel("Ce qu'apporte la mise à jour")
                Card { Text(readableNotes(it), fontSize = 15.sp, lineHeight = 21.sp) }
            }
        }
        if (section == "apropos") Card {
            Text("Rien ne sort de la maison : les fichiers vont directement du téléphone à l'ordinateur jumelé, chiffrés, sans compte ni cloud. " +
                "DomoTech lit les sauvegardes, il ne les modifie jamais ; il range seulement celles qui sont égarées (par appli, année, mois et semaine).", fontSize = 15.sp, lineHeight = 21.sp)
        }
    }
    forget?.let { pc ->
        val last = computers.size == 1
        Alert(onDismissRequest = { forget = null }, danger = true, title = { Text("Oublier ${pc.name} ?") },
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
                }) { Text("Oublier") }
            },
            dismissButton = { TextButton(onClick = { forget = null }) { Text("Annuler") } })
    }
    if (paste) PasteDialog(onDismiss = { paste = false }) { paste = false; add(it, pasted = true) }
    renaming?.let { pc ->
        AlertDialog(onDismissRequest = { renaming = null }, title = { Text("Renommer l'ordinateur") },
            text = {
                Column {
                    Text("Le nom affiché sur ce téléphone (par exemple « PC du salon »).", fontSize = 15.sp, lineHeight = 21.sp, color = c.onSurfaceVariant)
                    OutlinedTextField(newName, { newName = it }, singleLine = true, modifier = Modifier.fillMaxWidth().padding(top = 10.dp))
                }
            },
            confirmButton = { Button(onClick = { store.renameComputer(pc.fingerprint, newName); renaming = null }, enabled = newName.isNotBlank()) { Text("Renommer") } })
    }
}

/** Réglage « quand envoyer » : dès que possible, toutes les X heures, une fois par jour, à la main. */
@Composable
private fun ScheduleCard(app: EntrepotApp) {
    val store = app.store
    val revision by store.revision.collectAsStateWithLifecycle()
    val sch = remember(revision) { store.schedule }
    fun set(v: Schedule) { store.schedule = v; store.lastAutoRun = 0 }
    Choices(Schedule.Mode.entries.map { m ->
        m to when (m) {
            Schedule.Mode.ASAP -> "Dès qu'une sauvegarde est prête"
            Schedule.Mode.EVERY -> "Toutes les X heures"
            Schedule.Mode.DAILY -> "Une fois par jour, à partir d'une heure"
            Schedule.Mode.MANUAL -> "Seulement à la main"
        }
    }, sch.mode, detail = { m ->
        when (m) {
            Schedule.Mode.ASAP -> "Conseillé : rien ne se perd si le téléphone casse."
            Schedule.Mode.EVERY -> "Regroupe les envois."
            Schedule.Mode.DAILY -> "Dès que possible après l'heure choisie, une seule fois par jour."
            Schedule.Mode.MANUAL -> "Avec le bouton « Envoyer maintenant » de l'onglet Envois."
        }
    }) { set(sch.copy(mode = it)) }
    if (sch.mode == Schedule.Mode.EVERY) {
        GroupLabel("Toutes les")
        Segmented(listOf(1, 3, 6, 12).map { it to "$it h" }, sch.everyHours) { set(sch.copy(everyHours = it)) }
    }
    if (sch.mode == Schedule.Mode.DAILY) {
        GroupLabel("À partir de")
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(0, 3, 6, 9, 12, 15, 18, 20, 22).forEach { h -> FilterChip(sch.fromHour == h, { set(sch.copy(fromHour = h)) }, label = { Text("$h h") }) }
        }
    }
    Footnote("Les envois se font seulement sur le Wi-Fi. « Envoyer maintenant » marche toujours, quel que soit ce réglage.")
}

// ---------------------------------------------------------------------- Journal

@Composable
fun JournalScreen(app: EntrepotApp, onBack: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val revision by app.store.revision.collectAsStateWithLifecycle()
    val events = remember(revision) { app.store.events() }
    Column(Modifier.fillMaxSize()) {
        Bar("Journal", onBack)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 6.dp, bottom = LocalBottomPad.current)) {
            if (events.isEmpty()) item { Text("Rien pour l'instant.", color = c.onSurfaceVariant, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(32.dp)) }
            itemsIndexed(events) { i, e ->
                GroupRow(i == 0, i == events.lastIndex, inset = 52.dp) {
                    Icon(if (e.error) Icons.Rounded.ErrorOutline else Icons.Rounded.CheckCircle, if (e.error) "Problème" else null, tint = if (e.error) c.error else good(), modifier = Modifier.size(22.dp))
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text(e.text, fontSize = 15.sp, lineHeight = 20.sp)
                        Small(DateUtils.formatDateTime(app, e.time, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME))
                    }
                }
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
