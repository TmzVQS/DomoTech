package app.entrepot.apps.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.entrepot.apps.data.Status
import app.entrepot.apps.data.formatBytes
import app.entrepot.ui.Actions
import app.entrepot.ui.AlertDialog
import app.entrepot.ui.Card
import app.entrepot.ui.GroupLabel
import app.entrepot.ui.LocalActions
import app.entrepot.ui.MenuCard
import app.entrepot.ui.MenuRow
import app.entrepot.ui.Small
import app.entrepot.ui.Tone
import java.text.DateFormat
import java.util.Date
import java.util.Locale

/** Détail d'une appli : versions, nouveautés, et ce qu'on peut faire. */
@Composable
fun DetailSheet(vm: MainViewModel, row: Row, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val date = DateFormat.getDateInstance(DateFormat.LONG, Locale.FRANCE)
    AlertDialog(onDismissRequest = onDismiss, title = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            AppIcon(row, 52)
            Spacer(Modifier.width(14.dp))
            Column {
                Text(row.label)
                Small(row.app.repo)
            }
        }
    }, text = {
        Column {
            if (row.app.description.isNotBlank()) Text(row.app.description, fontSize = 15.sp, lineHeight = 21.sp, modifier = Modifier.padding(bottom = 14.dp))
            MenuCard(inset = 16.dp) {
                Info("Dernière version", row.app.version + (if (row.app.published > 0) " · publiée le " + date.format(Date(row.app.published)) else ""))
                Info("Taille du téléchargement", formatBytes(row.app.apkSize))
                Info("Sur ce téléphone", when (row.status) {
                    Status.NOT_INSTALLED -> if (row.app.packageName == null) "DomoTech ne sait pas reconnaître cette appli une fois installée" else "Pas installée"
                    else -> "Version ${row.installed?.version}" + (row.installed?.updatedAt?.let { " · mise à jour le " + date.format(Date(it)) } ?: "")
                })
            }
            val changes = row.app.changesSince(row.installed?.version).filter { it.notes.isNotBlank() || row.status == Status.UPDATE }
            if (changes.isNotEmpty()) {
                GroupLabel(
                    when {
                        row.status == Status.UPDATE && changes.size > 1 -> "Ce qu'apporte la mise à jour (${changes.size} versions depuis la ${row.installed?.version})"
                        row.status == Status.UPDATE -> "Ce qu'apporte la mise à jour"
                        else -> "Nouveautés de la ${row.app.version}"
                    })
                Card {
                    SelectionContainer {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            changes.forEach { v ->
                                Column {
                                    if (changes.size > 1) Text("Version ${v.version}", fontWeight = FontWeight.SemiBold)
                                    Text(v.notes.ifBlank { "Pas de notes pour cette version." }, fontSize = 15.sp, lineHeight = 21.sp)
                                }
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(14.dp))
            MenuCard {
                MenuRow(Icons.AutoMirrored.Rounded.OpenInNew, Tone.gray(), "Voir sur GitHub") { vm.openPage(row.app.page.ifBlank { "https://github.com/${row.app.repo}" }) }
                if (row.installed != null && row.app.packageName != vm.app.packageName) MenuRow(Icons.Rounded.Delete, Tone.red(), "Désinstaller") { vm.uninstall(row) }
            }
        }
    }, confirmButton = {
        // En cours : progression et annulation ; sinon le bouton principal sur toute la largeur
        if (row.task != null) CompositionLocalProvider(LocalActions provides Actions.NONE) {
            Card {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { Text("En cours", Modifier.weight(1f), color = c.onSurface); Action(vm, row) }
                TaskLine(vm, row, 0.dp)
            }
        } else Action(vm, row)
    })
}

@Composable
private fun Info(k: String, v: String) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp)) {
        Small(k)
        Text(v, fontSize = 15.sp, lineHeight = 21.sp)
    }
}
