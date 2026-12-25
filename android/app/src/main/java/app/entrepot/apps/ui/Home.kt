package app.entrepot.apps.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material3.CircularProgressIndicator
import app.entrepot.ui.Button
import app.entrepot.ui.Card
import app.entrepot.ui.ColorBar
import app.entrepot.ui.GroupRow
import app.entrepot.ui.IconBadge
import app.entrepot.ui.IconButton
import app.entrepot.ui.LocalBottomPad
import app.entrepot.ui.Messages
import app.entrepot.ui.OutlinedButton
import app.entrepot.ui.ScreenTitle
import app.entrepot.ui.SectionLabel
import app.entrepot.ui.Small
import app.entrepot.ui.TextButton
import app.entrepot.ui.TitledList
import app.entrepot.ui.Tone
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.entrepot.apps.data.Installer
import app.entrepot.apps.data.Status
import app.entrepot.apps.data.formatBytes
import kotlinx.coroutines.delay

@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun AppsScreen(vm: MainViewModel, onSettings: () -> Unit) {
    val rows by vm.rows.collectAsStateWithLifecycle()
    val refreshing by vm.refreshing.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    val lastCheck by vm.prefs.lastCheck.collectAsStateWithLifecycle()
    val owners by vm.prefs.owners.collectAsStateWithLifecycle()
    val owner = owners.joinToString(", ").ifBlank { "personne" }
    var detail by rememberSaveable { mutableStateOf<String?>(null) }
    // Autorisation d'installer : relue à chaque retour dans l'appli (on revient des réglages d'Android)
    var canInstall by remember { mutableStateOf(vm.canInstall()) }
    LifecycleResumeEffect(Unit) { canInstall = vm.canInstall(); onPauseOrDispose {} }
    // « il y a 3 min » mis à jour régulièrement
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LifecycleResumeEffect(Unit) { now = System.currentTimeMillis(); vm.onOpened(); onPauseOrDispose {} }
    LaunchedEffect(Unit) { while (true) { delay(30_000); now = System.currentTimeMillis() } }
    val snack = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { vm.messages.collect { snack.showSnackbar(it) } }
    LaunchedEffect(Unit) { vm.notices.collect { snack.showSnackbar(it) } }
    // Délai avant la prochaine vérification à la main (compte à rebours)
    val nextAllowed by vm.nextAllowed.collectAsStateWithLifecycle()
    var tick by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(nextAllowed) { while (System.currentTimeMillis() < nextAllowed) { tick = System.currentTimeMillis(); delay(((nextAllowed - tick - 1) % 1000 + 1).coerceIn(20, 1000)) }; tick = System.currentTimeMillis() }
    val wait = ((nextAllowed - tick + 999) / 1000).coerceAtLeast(0)
    val status = when {
        refreshing -> "Vérification…"
        wait > 0 && lastCheck != 0L -> "Vérifié ${ago(lastCheck, now)} · prochaine possible dans $wait s"
        lastCheck == 0L -> "Applis de $owner sur GitHub"
        else -> "Vérifié ${ago(lastCheck, now)}"
    }

    Box(Modifier.fillMaxSize()) {
        PullToRefreshBox(refreshing, onRefresh = vm::refreshByHand, modifier = Modifier.fillMaxSize()) {
            val list = rows
            val updates = list.orEmpty().filter { it.status == Status.UPDATE }
            val installed = list.orEmpty().filter { it.status == Status.UP_TO_DATE || it.status == Status.NEWER }
            val others = list.orEmpty().filter { it.status == Status.NOT_INSTALLED }
            TitledList("Apps") {
                item(key = "titre") {
                    ScreenTitle("Apps") {
                        IconButton(onClick = vm::refreshByHand, enabled = !refreshing && wait == 0L) { Icon(Icons.Rounded.Refresh, "Vérifier maintenant") }
                        IconButton(onClick = onSettings) { Icon(Icons.Rounded.Settings, "Réglages des applis") }
                    }
                    Small(status, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 10.dp))
                }
                when {
                    list == null && error == null -> item(key = "attente") { Box(Modifier.fillParentMaxWidth().fillParentMaxHeight(.6f), contentAlignment = Alignment.Center) { CircularProgressIndicator() } }
                    list.isNullOrEmpty() -> item(key = "vide") { EmptyState(error, owner, Modifier.fillParentMaxWidth().fillParentMaxHeight(.6f), vm::refreshByHand) }
                    else -> {
                        error?.let { e -> item(key = "error") { Banner(Icons.Rounded.CloudOff, Tone.gray(), e, "Réessayer", vm::refreshByHand) } }
                        if (!canInstall) item(key = "perm") {
                            Banner(Icons.Rounded.Warning, Tone.orange(), "Pour installer et mettre à jour, Android doit autoriser DomoTech à installer des applis.",
                                "Autoriser", vm::openInstallPermission)
                        }
                        if (updates.isNotEmpty()) {
                            item(key = "h-up") {
                                Section(if (updates.size == 1) "1 mise à jour" else "${updates.size} mises à jour") {
                                    val idle = updates.filter { it.task == null }
                                    if (updates.size > 1 && idle.isNotEmpty()) TextButton(onClick = { vm.install(idle) }) { Text("Tout mettre à jour") }
                                }
                            }
                        } else if (installed.isNotEmpty() && error == null) item(key = "ok") {
                            androidx.compose.foundation.layout.Row(Modifier.padding(horizontal = 20.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                                Icon(Icons.Rounded.CheckCircle, null, Modifier.size(20.dp), tint = Tone.good())
                                Text("Toutes tes applis sont à jour.", Modifier.padding(start = 8.dp), color = Tone.good(), fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
                            }
                        }
                        group("u-", updates, vm) { detail = it }
                        if (installed.isNotEmpty()) item(key = "h-in") { Section("Installées") }
                        group("i-", installed, vm) { detail = it }
                        if (others.isNotEmpty()) item(key = "h-new") { Section("À installer") }
                        group("n-", others, vm) { detail = it }
                    }
                }
            }
        }
        Messages(snack, Modifier.align(Alignment.BottomCenter).padding(bottom = LocalBottomPad.current))
    }
    val sel = rows?.firstOrNull { it.app.repo == detail }
    if (sel != null) DetailSheet(vm, sel) { detail = null }
}

/** Les applis d'une partie de la liste, dans une même carte. */
private fun androidx.compose.foundation.lazy.LazyListScope.group(prefix: String, rows: List<Row>, vm: MainViewModel, onOpen: (String) -> Unit) =
    itemsIndexed(rows, key = { _, r -> prefix + r.app.repo }) { i, r -> AppRow(vm, r, i == 0, i == rows.lastIndex) { onOpen(r.app.repo) } }

@Composable
private fun Section(title: String, trailing: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        SectionLabel(title, Modifier.weight(1f))
        Box(Modifier.padding(top = 12.dp)) { trailing() }
    }
}

@Composable
private fun Banner(icon: androidx.compose.ui.graphics.vector.ImageVector, tint: Color, text: String, action: String, onAction: () -> Unit) {
    Card(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBadge(icon, tint)
            Spacer(Modifier.width(14.dp))
            Text(text, fontSize = 15.sp, lineHeight = 20.sp, modifier = Modifier.weight(1f))
        }
        OutlinedButton(onClick = onAction, modifier = Modifier.fillMaxWidth().padding(top = 12.dp)) { Text(action) }
    }
}

@Composable
private fun EmptyState(error: String?, owner: String, modifier: Modifier, onRetry: () -> Unit) {
    Column(modifier.padding(32.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(if (error != null) Icons.Rounded.CloudOff else Icons.Rounded.Refresh, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(48.dp))
        Spacer(Modifier.height(12.dp))
        Text(error ?: "Aucune appli Android publiée par $owner pour l'instant.", textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Spacer(Modifier.height(16.dp))
        Button(onClick = onRetry) { Text("Réessayer") }
    }
}

/** Icône de l'appli installée, ou sa première lettre. */
@Composable
fun AppIcon(row: Row, size: Int = 48) {
    val context = LocalContext.current
    val bmp = remember(row.app.packageName, row.installed?.updatedAt) {
        app.entrepot.apps.data.Installed.icon(context, row.app.packageName)?.toBitmap(size * 3, size * 3)?.asImageBitmap()
    }
    if (bmp != null) Image(bmp, null, Modifier.size(size.dp))
    else Box(Modifier.size(size.dp).clip(RoundedCornerShape((size / 4).dp)).background(tint(row.app.name)), contentAlignment = Alignment.Center) {
        Text(row.label.take(1).uppercase(), color = Color.White, fontSize = (size / 2.2).sp, fontWeight = FontWeight.Bold)
    }
}

private fun tint(name: String): Color {
    val palette = listOf(0xFF3B6FD8, 0xFFD8573B, 0xFF2E9E6A, 0xFF8E52C8, 0xFFC7902A, 0xFF2A8FA8)
    return Color(palette[Math.floorMod(name.hashCode(), palette.size)])
}

@Composable
private fun AppRow(vm: MainViewModel, row: Row, first: Boolean, last: Boolean, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    // Gros texte : le bouton passe sous le nom, pour ne pas l'écraser
    val large = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.15f
    GroupRow(first, last, inset = 78.dp, onClick = onClick, padding = PaddingValues(start = 16.dp, end = 12.dp, top = 11.dp, bottom = 11.dp)) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                AppIcon(row)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(row.label, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(statusLine(row), fontSize = 13.sp, lineHeight = 17.sp, color = if (row.status == Status.UPDATE) c.primary else c.onSurfaceVariant,
                        maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                if (!large) { Spacer(Modifier.width(8.dp)); Action(vm, row) }
            }
            if (large) Box(Modifier.padding(start = 62.dp, top = 6.dp)) { Action(vm, row) }
            // Aperçu de ce qu'apporte la mise à jour (tout le détail en touchant la ligne)
            if (row.status == Status.UPDATE && row.task == null) {
                val lines = remember(row.app, row.installed?.version) { changesPreview(row) }
                if (lines.isNotEmpty()) Text(lines, fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant, maxLines = 3, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(start = 62.dp, top = 6.dp))
            }
            TaskLine(vm, row)
        }
    }
}

/** Les premières nouveautés depuis la version installée, en une ligne par point. */
fun changesPreview(row: Row): String {
    val changes = row.app.changesSince(row.installed?.version)
    val points = changes.flatMap { it.notes.lines() }.map { it.trim().removePrefix("• ").trim() }.filter { it.isNotBlank() }
    return points.joinToString("\n") { "• $it" }
}

fun statusLine(row: Row): String {
    val v = row.installed?.version
    return when (row.status) {
        Status.UPDATE -> "$v → ${row.app.version} · ${formatBytes(row.app.apkSize)}"
        Status.UP_TO_DATE -> "Version $v · à jour"
        Status.NEWER -> "Version $v (plus récente que la dernière publiée, ${row.app.version})"
        Status.NOT_INSTALLED -> (if (row.app.packageName == null) "Version ${row.app.version}" else "Version ${row.app.version} · ${formatBytes(row.app.apkSize)}") +
            row.app.description.takeIf { it.isNotBlank() }?.let { "\n$it" }.orEmpty()
    }
}

/** Bouton principal d'une ligne : installer, mettre à jour, ouvrir, ou annuler ce qui est en cours. */
@Composable
fun Action(vm: MainViewModel, row: Row) {
    val t = row.task
    when {
        t != null -> Row(verticalAlignment = Alignment.CenterVertically) {
            when (t) {
                is Installer.Task.Downloading -> Text("${(t.progress * 100).toInt()} %", fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.primary)
                else -> CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.5.dp)
            }
            IconButton(onClick = { vm.cancel(row) }) { Icon(Icons.Rounded.Close, "Annuler") }
        }
        row.status == Status.UPDATE -> TextButton(onClick = { vm.install(listOf(row)) }) { Text("Mettre à jour") }
        row.status == Status.NOT_INSTALLED -> TextButton(onClick = { vm.install(listOf(row)) }) { Text("Installer") }
        // Dépôt lui-même : déjà ouvert
        row.app.packageName != null && row.app.packageName != vm.app.packageName ->
            TextButton(onClick = { vm.open(row) }) { Text("Ouvrir") }
    }
}

/** Sous la ligne : progression du téléchargement, installation, confirmation à donner. */
@Composable
fun TaskLine(vm: MainViewModel, row: Row, start: androidx.compose.ui.unit.Dp = 62.dp) {
    val c = MaterialTheme.colorScheme
    when (val t = row.task) {
        Installer.Task.Queued -> Text("En attente…", fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(start = start, top = 6.dp))
        is Installer.Task.Downloading -> Column(Modifier.padding(start = start, top = 8.dp)) {
            ColorBar(t.progress, c.primary)
            Text("Téléchargement : ${formatBytes(t.done)} sur ${formatBytes(t.total)}", fontSize = 12.sp, lineHeight = 16.sp, color = c.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp))
        }
        is Installer.Task.Installing -> TaskAsk("Installation…", start) {
            if (t.confirmable) TextButton(onClick = { vm.showConfirmation(row) }) { Text("Afficher la confirmation") }
        }
        Installer.Task.ReadyToInstall -> Text("Téléchargée · installation juste après celle en cours", fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant,
            modifier = Modifier.padding(start = start, top = 6.dp))
        Installer.Task.WaitingConfirmation -> TaskAsk("Android attend ta confirmation", start) {
            TextButton(onClick = { vm.showConfirmation(row) }) { Text("Confirmer") }
        }
        null -> {}
    }
}

/** Texte et bouton d'une installation : côte à côte, ou l'un sous l'autre si la place manque (gros texte, petit écran). */
@Composable
private fun TaskAsk(text: String, start: androidx.compose.ui.unit.Dp, button: @Composable () -> Unit) =
    androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth().padding(start = start, top = 6.dp), horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.padding(end = 8.dp), fontSize = 13.sp, lineHeight = 17.sp, color = MaterialTheme.colorScheme.primary)
        button()
    }

/** « à l'instant », « il y a 5 min », « il y a 2 h », « hier »… */
fun ago(t: Long, now: Long): String {
    val m = (now - t) / 60_000
    return when {
        m < 1 -> "à l'instant"
        m < 60 -> "il y a $m min"
        m < 24 * 60 -> "il y a ${m / 60} h"
        m < 48 * 60 -> "hier"
        else -> "il y a ${m / (24 * 60)} jours"
    }
}
