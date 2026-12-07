package app.entrepot.apps.ui

import android.Manifest
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.entrepot.BuildConfig

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppsSettings(vm: MainViewModel, onBack: () -> Unit) {
    BackHandler { onBack() }
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    val owners by vm.prefs.owners.collectAsStateWithLifecycle()
    val autoCheck by vm.prefs.autoCheck.collectAsStateWithLifecycle()
    val autoInstall by vm.prefs.autoInstall.collectAsStateWithLifecycle()
    var account by remember { mutableStateOf("") }
    var accountError by remember { mutableStateOf<String?>(null) }
    var removing by remember { mutableStateOf<String?>(null) }
    val focus = LocalFocusManager.current
    fun add() { accountError = vm.addOwner(account); if (accountError == null) { account = ""; focus.clearFocus() } }
    fun notifAllowed() = androidx.core.app.NotificationManagerCompat.from(context).areNotificationsEnabled()
    var notif by remember { mutableStateOf(notifAllowed()) }
    var canInstall by remember { mutableStateOf(vm.canInstall()) }
    LifecycleResumeEffect(Unit) { notif = notifAllowed(); canInstall = vm.canInstall(); onPauseOrDispose {} }
    val askNotif = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { notif = it }

    removing?.let { o ->
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Ne plus suivre « $o » ?") },
            text = { Text("Ses applis disparaissent de la liste des Apps. Celles déjà installées restent sur le téléphone.") },
            confirmButton = { TextButton(onClick = { vm.removeOwner(o); removing = null }) { Text("Ne plus suivre", color = c.error) } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Annuler") } },
        )
    }
    Scaffold(topBar = {
        TopAppBar(title = { Text("Applis") },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Retour") } })
    }) { pad ->
        Column(Modifier.padding(pad).fillMaxSize().verticalScroll(rememberScrollState())) {
            Title("Comptes GitHub suivis")
            Text("DomoTech propose les applis Android publiées (avec un APK) par ces comptes, y compris celles qui seront publiées plus tard.",
                fontSize = 14.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 24.dp))
            owners.forEach { o ->
                Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Person, null, tint = c.onSurfaceVariant)
                    Text(o, fontSize = 16.sp, modifier = Modifier.weight(1f).padding(start = 16.dp))
                    IconButton(onClick = { removing = o }) { Icon(Icons.Rounded.Close, "Ne plus suivre $o") }
                }
            }
            if (owners.isEmpty()) Text("Aucun compte suivi.", fontSize = 15.sp, color = c.error, modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp))
            Row(Modifier.padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(account, { account = it; accountError = null }, label = { Text("Ajouter un compte") },
                    placeholder = { Text("nom ou lien du profil") }, singleLine = true, isError = accountError != null,
                    supportingText = accountError?.let { e -> { Text(e) } },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { add() }),
                    modifier = Modifier.weight(1f))
                TextButton(enabled = account.isNotBlank(), onClick = { add() }) { Text("Ajouter") }
            }
            HorizontalDivider(Modifier.padding(vertical = 8.dp))
            Title("Mises à jour")
            Toggle("Vérifier automatiquement", "Environ deux fois par jour, même quand DomoTech est fermé.", autoCheck) { vm.setAutoCheck(it) }
            Toggle("Installer automatiquement en Wi-Fi",
                "Les mises à jour des applis installées depuis DomoTech s'installent seules. Les autres sont signalées par une notification.",
                autoInstall, enabled = autoCheck) { vm.prefs.setAutoInstall(it) }
            val keepOn by vm.prefs.keepScreenOn.collectAsStateWithLifecycle()
            Toggle("Garder l'écran allumé pendant les installations",
                "Comme un GPS : l'écran ne s'éteint pas tant qu'une appli se télécharge ou s'installe, pour qu'Android puisse demander l'installation tout de suite.",
                keepOn) { vm.prefs.setKeepScreenOn(it) }
            val downloads by vm.prefs.downloads.collectAsStateWithLifecycle()
            Column(Modifier.padding(horizontal = 24.dp, vertical = 10.dp)) {
                Text("Téléchargements simultanés : $downloads", fontSize = 16.sp)
                Text("Plusieurs applis se téléchargent en même temps ; Android les installe ensuite une par une.",
                    fontSize = 13.sp, color = c.onSurfaceVariant)
                androidx.compose.material3.Slider(downloads.toFloat(), { vm.prefs.setDownloads(Math.round(it)) },
                    valueRange = 1f..6f, steps = 4)
            }
            val cooldown by vm.prefs.cooldown.collectAsStateWithLifecycle()
            Column(Modifier.padding(horizontal = 24.dp, vertical = 10.dp)) {
                Text("Délai entre deux vérifications", fontSize = 16.sp)
                Text("Évite de vérifier trop souvent à la main : GitHub limite à 60 demandes par heure sans compte.",
                    fontSize = 13.sp, color = c.onSurfaceVariant)
                androidx.compose.foundation.layout.Row(Modifier.padding(top = 6.dp), horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) {
                    listOf(0 to "Aucun", 5 to "5 s", 10 to "10 s", 15 to "15 s").forEach { (v, l) ->
                        androidx.compose.material3.FilterChip(cooldown == v, { vm.prefs.setCooldown(v) }, label = { Text(l) })
                    }
                }
            }
            if (!notif) Line("Notifications désactivées", "Autorise-les pour être prévenu des nouvelles versions.", "Autoriser") {
                if (android.os.Build.VERSION.SDK_INT >= 33) askNotif.launch(Manifest.permission.POST_NOTIFICATIONS)
                else context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName))
            }
            if (!canInstall) Line("Installation d'applis non autorisée", "Android doit autoriser DomoTech à installer des applis.", "Autoriser") {
                vm.openInstallPermission()
            }
        }
    }
}

@Composable
private fun Title(t: String) = Text(t, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.primary,
    modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 16.dp, bottom = 6.dp))

@Composable
private fun Toggle(title: String, sub: String, value: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(enabled) { onChange(!value) }.padding(horizontal = 24.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, fontSize = 16.sp, color = if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant)
            Text(sub, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(value && enabled, onChange, enabled = enabled)
    }
}

@Composable
private fun Line(title: String, sub: String, action: String, onAction: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 12.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 16.sp)
            Text(sub, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        TextButton(onClick = onAction) { Text(action) }
    }
}
