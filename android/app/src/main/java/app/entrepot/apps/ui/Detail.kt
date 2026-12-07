package app.entrepot.apps.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.entrepot.apps.data.Status
import app.entrepot.apps.data.formatBytes
import java.text.DateFormat
import java.util.Date
import java.util.Locale

/** Détail d'une appli : versions, nouveautés, et ce qu'on peut faire. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DetailSheet(vm: MainViewModel, row: Row, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val date = DateFormat.getDateInstance(DateFormat.LONG, Locale.FRANCE)
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 32.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                AppIcon(row, 56)
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(1f)) {
                    Text(row.label, fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
                    Text(row.app.repo, fontSize = 13.sp, color = c.onSurfaceVariant)
                }
                Action(vm, row)
            }
            TaskLine(vm, row)
            if (row.app.description.isNotBlank()) Text(row.app.description, fontSize = 15.sp, modifier = Modifier.padding(top = 16.dp))
            Spacer(Modifier.height(16.dp))
            HorizontalDivider()
            Info("Dernière version", row.app.version + (if (row.app.published > 0) " · publiée le " + date.format(Date(row.app.published)) else ""))
            Info("Taille du téléchargement", formatBytes(row.app.apkSize))
            Info("Sur ce téléphone", when (row.status) {
                Status.NOT_INSTALLED -> if (row.app.packageName == null) "DomoTech ne sait pas reconnaître cette appli une fois installée" else "Pas installée"
                else -> "Version ${row.installed?.version}" + (row.installed?.updatedAt?.let { " · mise à jour le " + date.format(Date(it)) } ?: "")
            })
            val changes = row.app.changesSince(row.installed?.version).filter { it.notes.isNotBlank() || row.status == Status.UPDATE }
            if (changes.isNotEmpty()) {
                Text(
                    when {
                        row.status == Status.UPDATE && changes.size > 1 -> "Ce qu'apporte la mise à jour (${changes.size} versions depuis la ${row.installed?.version})"
                        row.status == Status.UPDATE -> "Ce qu'apporte la mise à jour"
                        else -> "Nouveautés de la ${row.app.version}"
                    },
                    fontSize = 13.sp, color = c.primary, modifier = Modifier.padding(top = 12.dp))
                SelectionContainer {
                    Column {
                        changes.forEach { v ->
                            if (changes.size > 1) Text("Version ${v.version}", fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 8.dp))
                            Text(v.notes.ifBlank { "Pas de notes pour cette version." }, fontSize = 15.sp, lineHeight = 21.sp, modifier = Modifier.padding(top = 2.dp))
                        }
                    }
                }
            }
            Spacer(Modifier.height(20.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { vm.openPage(row.app.page.ifBlank { "https://github.com/${row.app.repo}" }) }) { Text("Voir sur GitHub") }
                if (row.installed != null && row.app.packageName != vm.app.packageName) {
                    TextButton(onClick = { vm.uninstall(row) }) { Text("Désinstaller", color = c.error) }
                }
            }
        }
    }
}

@Composable
private fun Info(k: String, v: String) {
    Column(Modifier.padding(vertical = 7.dp)) {
        Text(k, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(v, fontSize = 15.sp)
    }
}
