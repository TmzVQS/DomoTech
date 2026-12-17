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
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.nestedscroll.nestedScroll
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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppsScreen(vm: MainViewModel, onSettings: () -> Unit) {
    val rows by vm.rows.collectAsStateWithLifecycle()
    val refreshing by vm.refreshing.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    val lastCheck by vm.prefs.lastCheck.collectAsStateWithLifecycle()
    val owners by vm.prefs.owners.collectAsStateWithLifecycle()
    val owner = owners.joinToString(", ").ifBlank { "personne" }
    var detail by remember { mutableStateOf<String?>(null) }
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
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()

    Scaffold(
        modifier = Modifier.nestedScroll(scroll.nestedScrollConnection),
        snackbarHost = { SnackbarHost(snack) },
        topBar = {
            LargeTopAppBar(
                title = {
                    Column {
                        Text("Apps")
                        Text(
                            when {
                                refreshing -> "Vérification…"
                                wait > 0 && lastCheck != 0L -> "Vérifié ${ago(lastCheck, now)} · prochaine possible dans $wait s"
                                lastCheck == 0L -> "Applis de $owner sur GitHub"
                                else -> "Vérifié ${ago(lastCheck, now)}"
                            },
                            fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                },
                actions = {
                    IconButton(onClick = vm::refreshByHand, enabled = !refreshing && wait == 0L) { Icon(Icons.Rounded.Refresh, "Vérifier maintenant") }
                    IconButton(onClick = onSettings) { Icon(Icons.Rounded.Settings, "Réglages des applis") }
                },
                scrollBehavior = scroll,
            )
        },
    ) { pad ->
        PullToRefreshBox(refreshing, onRefresh = vm::refreshByHand, modifier = Modifier.padding(pad).fillMaxSize()) {
            val list = rows
            when {
                list == null && error == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                list.isNullOrEmpty() -> EmptyState(error, owner, vm::refreshByHand)
                else -> {
                    val updates = list.filter { it.status == Status.UPDATE }
                    val installed = list.filter { it.status == Status.UP_TO_DATE || it.status == Status.NEWER }
                    val others = list.filter { it.status == Status.NOT_INSTALLED }
                    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                        error?.let { e -> item(key = "error") { Banner(Icons.Rounded.CloudOff, e, "Réessayer", vm::refreshByHand) } }
                        if (!canInstall) item(key = "perm") {
                            Banner(Icons.Rounded.Warning, "Pour installer et mettre à jour, Android doit autoriser DomoTech à installer des applis.",
                                "Autoriser", vm::openInstallPermission)
                        }
                        if (updates.isNotEmpty()) {
                            item(key = "h-up") {
                                Section(if (updates.size == 1) "1 mise à jour" else "${updates.size} mises à jour") {
                                    val idle = updates.filter { it.task == null }
                                    if (updates.size > 1 && idle.isNotEmpty()) TextButton(onClick = { vm.install(idle) }) { Text("Tout mettre à jour") }
                                }
                            }
                            items(updates, key = { "u-" + it.app.repo }) { AppRow(vm, it) { detail = it.app.repo } }
                        } else if (installed.isNotEmpty() && error == null) item(key = "ok") {
                            Text("Toutes tes applis sont à jour.", Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
                                color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.Medium)
                        }
                        if (installed.isNotEmpty()) {
                            item(key = "h-in") { Section("Installées") }
                            items(installed, key = { "i-" + it.app.repo }) { AppRow(vm, it) { detail = it.app.repo } }
                        }
                        if (others.isNotEmpty()) {
                            item(key = "h-new") { Section("À installer") }
                            items(others, key = { "n-" + it.app.repo }) { AppRow(vm, it) { detail = it.app.repo } }
                        }
                    }
                }
            }
        }
    }
    val sel = rows?.firstOrNull { it.app.repo == detail }
    if (sel != null) DetailSheet(vm, sel) { detail = null }
}

@Composable
private fun Section(title: String, trailing: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 12.dp, top = 16.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.primary, modifier = Modifier.weight(1f))
        trailing()
    }
}

@Composable
private fun Banner(icon: androidx.compose.ui.graphics.vector.ImageVector, text: String, action: String, onAction: () -> Unit) {
    Card(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
        Row(Modifier.padding(start = 16.dp, end = 8.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = MaterialTheme.colorScheme.onSecondaryContainer)
            Spacer(Modifier.width(12.dp))
            Text(text, fontSize = 14.sp, color = MaterialTheme.colorScheme.onSecondaryContainer, modifier = Modifier.weight(1f))
            TextButton(onClick = onAction) { Text(action) }
        }
    }
}

@Composable
private fun EmptyState(error: String?, owner: String, onRetry: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(32.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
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
private fun AppRow(vm: MainViewModel, row: Row, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            AppIcon(row)
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(row.label, fontSize = 17.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(statusLine(row), fontSize = 13.sp, color = if (row.status == Status.UPDATE) c.primary else c.onSurfaceVariant,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.width(8.dp))
            Action(vm, row)
        }
        // Aperçu de ce qu'apporte la mise à jour (tout le détail en touchant la ligne)
        if (row.status == Status.UPDATE && row.task == null) {
            val lines = remember(row.app, row.installed?.version) { changesPreview(row) }
            if (lines.isNotEmpty()) Text(lines, fontSize = 13.sp, color = c.onSurfaceVariant, maxLines = 3, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = 64.dp, top = 4.dp))
        }
        TaskLine(vm, row)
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
        row.status == Status.UPDATE -> FilledTonalButton(onClick = { vm.install(listOf(row)) }) { Text("Mettre à jour") }
        row.status == Status.NOT_INSTALLED -> FilledTonalButton(onClick = { vm.install(listOf(row)) }) { Text("Installer") }
        // Dépôt lui-même : déjà ouvert
        row.app.packageName != null && row.app.packageName != vm.app.packageName ->
            OutlinedButton(onClick = { vm.open(row) }) { Text("Ouvrir") }
    }
}

/** Sous la ligne : progression du téléchargement, installation, confirmation à donner. */
@Composable
fun TaskLine(vm: MainViewModel, row: Row) {
    val c = MaterialTheme.colorScheme
    when (val t = row.task) {
        Installer.Task.Queued -> Text("En attente…", fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(start = 64.dp, top = 6.dp))
        is Installer.Task.Downloading -> Column(Modifier.padding(start = 64.dp, top = 8.dp)) {
            LinearProgressIndicator({ t.progress }, Modifier.fillMaxWidth())
            Text("Téléchargement : ${formatBytes(t.done)} sur ${formatBytes(t.total)}", fontSize = 12.sp, color = c.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp))
        }
        is Installer.Task.Installing -> Row(Modifier.padding(start = 64.dp, top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Installation…", fontSize = 13.sp, color = c.primary, modifier = Modifier.weight(1f))
            if (t.confirmable) TextButton(onClick = { vm.showConfirmation(row) }) { Text("Afficher la confirmation", fontSize = 13.sp) }
        }
        Installer.Task.ReadyToInstall -> Text("Téléchargée · installation juste après celle en cours", fontSize = 13.sp, color = c.onSurfaceVariant,
            modifier = Modifier.padding(start = 64.dp, top = 6.dp))
        Installer.Task.WaitingConfirmation -> Row(Modifier.padding(start = 64.dp, top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Android attend ta confirmation", fontSize = 13.sp, color = c.primary, modifier = Modifier.weight(1f))
            TextButton(onClick = { vm.showConfirmation(row) }) { Text("Confirmer", fontSize = 13.sp) }
        }
        null -> {}
    }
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
