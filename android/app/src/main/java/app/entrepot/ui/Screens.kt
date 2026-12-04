package app.entrepot.ui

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
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Insights
import androidx.compose.material.icons.rounded.MonitorHeart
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
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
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
    Source.MELODYX -> Icons.Rounded.MusicNote
    Source.NUTRIFOOD -> Icons.Rounded.Restaurant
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

private fun scanOptions() = ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Vise le QR code affiché par l'Entrepôt sur l'ordinateur")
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
fun HomeScreen(app: EntrepotApp, onSettings: () -> Unit, onJournal: () -> Unit, onStats: () -> Unit) {
    val store = app.store
    val computer by store.computer.collectAsStateWithLifecycle()
    val state by app.sync.state.collectAsStateWithLifecycle()
    val revision by store.revision.collectAsStateWithLifecycle()
    val update by app.updater.state.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val c = MaterialTheme.colorScheme
    var sending by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    // État de l'ordinateur rafraîchi toutes les 10 s, seulement tant que cet écran est affiché
    LaunchedEffect(Unit) {
        while (true) {
            app.sync.check()
            delay(10_000)
        }
    }
    LaunchedEffect(Unit) { if (app.updater.enabled) app.updater.check() }
    val pc = computer ?: return
    Column(Modifier.fillMaxSize()) {
        Bar("Entrepôt") {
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
            val l = look(state, pc.name, store.lastContact)
            Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (state is ComputerState.Sending || state == ComputerState.Unknown) {
                        Box(Modifier.size(52.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(30.dp), strokeWidth = 3.dp) }
                    } else IconBadge(l.icon, l.color, 52)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text(l.title, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
                        Text(l.detail, fontSize = 14.sp, color = c.onSurfaceVariant)
                    }
                }
                store.wake?.let { w ->
                    HorizontalDivider(Modifier.padding(vertical = 12.dp), color = c.outlineVariant)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Schedule, null, tint = c.onSurfaceVariant, modifier = Modifier.size(18.dp))
                        Text("  Réveil chaque nuit à ${hour(w)} : envoi prévu juste après", fontSize = 13.5.sp, color = c.onSurfaceVariant)
                    }
                }
                if (state is ComputerState.Error && (state as ComputerState.Error).repair) {
                    TextButton(onClick = onSettings, modifier = Modifier.padding(top = 6.dp)) { Text("Rejumeler dans Réglages") }
                }
            }
            Button(onClick = {
                sending = true
                result = null
                scope.launch {
                    val r = app.sync.run(force = true)
                    sending = false
                    result = when {
                        r.sent > 0 -> "${r.sent} sauvegarde${if (r.sent > 1) "s" else ""} envoyée${if (r.sent > 1) "s" else ""}"
                        r.error != null -> r.error
                        r.reached -> "Tout est déjà sur l'ordinateur"
                        else -> null
                    }
                }
            }, enabled = !sending, shape = RoundedCornerShape(14.dp), modifier = Modifier.fillMaxWidth().padding(top = 14.dp).height(54.dp)) {
                if (sending) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = c.onPrimary)
                else Text("Envoyer maintenant", fontSize = 16.sp, fontWeight = FontWeight.Medium)
            }
            result?.let { Text(it, fontSize = 13.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp, start = 4.dp)) }

            SectionTitle("Statistiques")
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(c.surfaceContainer)
                .border(1.dp, c.outlineVariant, RoundedCornerShape(18.dp)).clickable(onClick = onStats).padding(18.dp),
                verticalAlignment = Alignment.CenterVertically) {
                IconBadge(Icons.Rounded.Insights, c.primary, 44)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text("Voir les statistiques", fontWeight = FontWeight.Medium, fontSize = 16.sp)
                    Text("NutriFood, MeloDyx et Moni-vie en graphiques", fontSize = 13.5.sp, color = c.onSurfaceVariant)
                }
                Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = c.onSurfaceVariant)
            }

            SectionTitle("Sauvegardes")
            val sent = remember(revision) { store.sent() }
            Card {
                Source.entries.forEachIndexed { i, s ->
                    if (i > 0) HorizontalDivider(Modifier.padding(vertical = 12.dp), color = c.outlineVariant)
                    val folder = store.folder(s)
                    val files = remember(revision, folder) { store.files(s) }
                    val latest = files?.maxByOrNull { it.modified }
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().clickable(enabled = folder == null || files == null, onClick = onSettings)) {
                        IconBadge(s.icon(), c.primary, 40)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(s.label, fontWeight = FontWeight.Medium, fontSize = 16.sp)
                            Text(when {
                                folder == null -> "Pas de dossier choisi"
                                files == null -> "Dossier inaccessible"
                                latest == null -> "Aucune sauvegarde dans le dossier"
                                else -> "Dernière sauvegarde ${ago(latest.modified)}"
                            }, fontSize = 13.5.sp, color = if (folder != null && files == null) c.error else c.onSurfaceVariant)
                        }
                        when {
                            folder == null || files == null -> Chip("Choisir", c.primary)
                            latest == null -> Chip("Vide", c.onSurfaceVariant)
                            latest.key in sent -> Chip("Envoyée", good())
                            else -> Chip("En attente", warn())
                        }
                    }
                }
            }
            Text("Les envois se font tout seuls sur le Wi-Fi, au plus tard dans l'heure qui suit une sauvegarde. Rien ne part en 4G, et rien ne quitte la maison.",
                fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp, vertical = 16.dp))
        }
    }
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

    fun accept(text: String?) {
        if (text == null) return
        val pc = Computer.parse(text)
        if (pc == null) { problem = "Ce QR code n'est pas celui de l'Entrepôt. Ouvre l'Entrepôt sur l'ordinateur, page « Jumeler un téléphone »."; return }
        problem = null
        store.setComputer(pc)
        step = 1
        testing = true
        scope.launch {
            val s = app.sync.check()
            testing = false
            when (s) {
                is ComputerState.Online, ComputerState.Asleep -> { store.log("Jumelé avec ${pc.name}"); step = 2 }
                ComputerState.NoWifi -> problem = "Le téléphone n'est pas sur le Wi-Fi. Connecte-le au même Wi-Fi que l'ordinateur, puis réessaie."
                is ComputerState.Error -> problem = s.message
                else -> problem = "L'ordinateur ne répond pas. Vérifie que l'Entrepôt y est ouvert et que les deux sont sur le même Wi-Fi."
            }
        }
    }
    val scanner = rememberScanner { accept(it) }
    val notif = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { finish(app, onDone) }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 24.dp)) {
        Text("Entrepôt", fontSize = 34.sp, fontWeight = FontWeight.Bold)
        Text("Les sauvegardes de Moni-vie, MeloDyx et NutriFood partent toutes seules vers ton ordinateur, par le Wi-Fi de la maison.",
            fontSize = 15.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp, bottom = 22.dp))
        Card {
            StepTitle(1, "Jumeler l'ordinateur", done = step > 1)
            if (step <= 1) {
                Text("Sur l'ordinateur, ouvre l'Entrepôt (Mac, Linux ou Windows), page « Jumeler un téléphone » : un QR code s'affiche.", fontSize = 15.sp)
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
            if (step >= 2) {
                Text("Indique où chaque appli range ses sauvegardes. Entrepôt les lit seulement, il ne les modifie jamais.", fontSize = 15.sp,
                    color = c.onSurfaceVariant, modifier = Modifier.padding(bottom = 6.dp))
                Source.entries.forEachIndexed { i, s ->
                    if (i > 0) HorizontalDivider(color = c.outlineVariant)
                    FolderRow(app, s)
                }
            } else Text("Après le jumelage.", color = c.onSurfaceVariant)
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
    if (paste) PasteDialog(onDismiss = { paste = false }) { paste = false; accept(it) }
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
private fun FolderRow(app: EntrepotApp, s: Source) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val revision by store.revision.collectAsStateWithLifecycle()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) runCatching { store.setFolder(s, uri) }.onFailure { store.log("${s.label} : dossier refusé (${it.message})", error = true) }
    }
    val folder = remember(revision) { store.folder(s) }
    val files = remember(revision, folder) { if (folder == null) null else store.files(s) }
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
            files == null -> "Dossier inaccessible : choisis-le à nouveau." to c.error
            files.isEmpty() -> "Aucune sauvegarde ${s.label} ici (fichiers comme ${s.example}). Vérifie le dossier, ou lance une sauvegarde dans ${s.label}." to warn()
            else -> "${files.size} sauvegarde${if (files.size > 1) "s" else ""} trouvée${if (files.size > 1) "s" else ""}" to good()
        }
        Text(text, fontSize = 13.5.sp, color = color, modifier = Modifier.padding(start = 50.dp, top = 6.dp))
    }
}

// ---------------------------------------------------------------------- Réglages

@Composable
fun SettingsScreen(app: EntrepotApp, onBack: () -> Unit) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val computer by store.computer.collectAsStateWithLifecycle()
    val update by app.updater.state.collectAsStateWithLifecycle()
    var forget by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val scanner = rememberScanner { text ->
        val pc = text?.let { Computer.parse(it) }
        if (text != null && pc == null) message = "Ce QR code n'est pas celui de l'Entrepôt."
        if (pc != null) {
            store.setComputer(pc)
            store.log("Rejumelé avec ${pc.name}")
            message = "Rejumelé avec ${pc.name}"
            scope.launch { app.sync.check(); SyncWorker.now(app) }
        }
    }
    Column(Modifier.fillMaxSize()) {
        Bar("Réglages", onBack)
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            SectionTitle("Ordinateur")
            Card {
                computer?.let { pc ->
                    Text(pc.name, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                    Text("Adresse ${store.lastIp ?: pc.ip ?: pc.host}, port ${pc.port}", fontSize = 13.5.sp, color = c.onSurfaceVariant)
                    Text("Empreinte de sécurité ${pc.fingerprint.take(16)}…", fontSize = 13.5.sp, color = c.onSurfaceVariant)
                    store.wake?.let { Text("Se réveille chaque nuit à ${hour(it)} pour recevoir", fontSize = 13.5.sp, color = c.onSurfaceVariant) }
                }
                Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { scanner.launch(scanOptions()) }, shape = RoundedCornerShape(12.dp)) { Text("Rejumeler") }
                    TextButton(onClick = { forget = true }) { Text("Oublier cet ordinateur", color = c.error) }
                }
                message?.let { Text(it, color = c.primary, modifier = Modifier.padding(top = 4.dp)) }
            }
            SectionTitle("Dossiers des sauvegardes")
            Card {
                Source.entries.forEachIndexed { i, s ->
                    if (i > 0) HorizontalDivider(color = c.outlineVariant)
                    FolderRow(app, s)
                }
            }
            SectionTitle("Mises à jour")
            Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Version ${BuildConfig.VERSION_NAME}", fontWeight = FontWeight.Medium)
                        Text(when (val u = update) {
                            Updater.State.UpToDate -> "Entrepôt est à jour."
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
                    Text(it.replace(Regex("(?m)^- "), "• "), fontSize = 14.sp)
                }
            }
            SectionTitle("À propos")
            Card {
                Text("Rien ne sort de la maison : les fichiers vont directement du téléphone à l'ordinateur jumelé, chiffrés, sans compte ni cloud. " +
                    "Entrepôt lit les sauvegardes, il ne les modifie jamais.", fontSize = 14.sp)
            }
            Spacer(Modifier.height(28.dp))
        }
    }
    if (forget) AlertDialog(onDismissRequest = { forget = false }, title = { Text("Oublier ${computer?.name} ?") },
        text = { Text("Plus rien ne sera envoyé tant que tu n'auras pas jumelé un ordinateur.") },
        confirmButton = {
            TextButton(onClick = {
                forget = false
                SyncWorker.cancel(app)
                store.onboarded = false
                store.wake = null
                store.setComputer(null)
            }) { Text("Oublier", color = c.error) }
        },
        dismissButton = { TextButton(onClick = { forget = false }) { Text("Annuler") } })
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
