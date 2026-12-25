package app.entrepot.apps.ui

import android.Manifest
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
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.Warning
import app.entrepot.ui.Alert
import app.entrepot.ui.CardRow
import app.entrepot.ui.Footnote
import app.entrepot.ui.GroupLabel
import app.entrepot.ui.IconBadge
import app.entrepot.ui.MenuCard
import app.entrepot.ui.MenuRow
import app.entrepot.ui.OutlinedTextField
import app.entrepot.ui.Segmented
import app.entrepot.ui.SoftClose
import app.entrepot.ui.Stepper
import app.entrepot.ui.SubScreen
import app.entrepot.ui.SwitchRow
import app.entrepot.ui.TextButton
import app.entrepot.ui.Tone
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

@Composable
fun AppsSettings(vm: MainViewModel, onBack: () -> Unit) {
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
        Alert(
            onDismissRequest = { removing = null }, danger = true,
            title = { Text("Ne plus suivre « $o » ?") },
            text = { Text("Ses applis disparaissent de la liste des Apps. Celles déjà installées restent sur le téléphone.") },
            confirmButton = { TextButton(onClick = { vm.removeOwner(o); removing = null }) { Text("Retirer") } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Annuler") } },
        )
    }
    SubScreen("Applis", onBack) {
        if (!notif || !canInstall) MenuCard(Modifier.padding(bottom = 4.dp)) {
            if (!notif) MenuRow(Icons.Rounded.NotificationsOff, Tone.red(), "Notifications désactivées", "Autorise-les pour être prévenu des nouvelles versions.", "Autoriser") {
                if (android.os.Build.VERSION.SDK_INT >= 33) askNotif.launch(Manifest.permission.POST_NOTIFICATIONS)
                else context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName))
            }
            if (!canInstall) MenuRow(Icons.Rounded.Warning, Tone.orange(), "Installation d'applis non autorisée", "Android doit autoriser DomoTech à installer des applis.", "Autoriser") {
                vm.openInstallPermission()
            }
        }
        GroupLabel("Comptes GitHub suivis")
        MenuCard {
            owners.forEach { o ->
                CardRow {
                    IconBadge(Icons.Rounded.Person, Tone.blue())
                    Text(o, Modifier.weight(1f).padding(start = 14.dp))
                    SoftClose("Ne plus suivre $o") { removing = o }
                }
            }
            if (owners.isEmpty()) CardRow { Text("Aucun compte suivi.", color = c.error) }
        }
        OutlinedTextField(account, { account = it; accountError = null }, label = { Text("Ajouter un compte") },
            placeholder = { Text("nom ou lien du profil") }, singleLine = true, isError = accountError != null,
            supportingText = accountError?.let { e -> { Text(e) } },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { add() }),
            trailingIcon = { TextButton(enabled = account.isNotBlank(), onClick = { add() }, modifier = Modifier.padding(end = 4.dp)) { Text("Ajouter") } },
            modifier = Modifier.fillMaxWidth().padding(top = 6.dp))
        Footnote("DomoTech propose les applis Android publiées (avec un APK) par ces comptes, y compris celles qui seront publiées plus tard.")

        GroupLabel("Mises à jour")
        val keepOn by vm.prefs.keepScreenOn.collectAsStateWithLifecycle()
        val downloads by vm.prefs.downloads.collectAsStateWithLifecycle()
        val cooldown by vm.prefs.cooldown.collectAsStateWithLifecycle()
        MenuCard(inset = 16.dp) {
            SwitchRow("Vérifier automatiquement", "Environ deux fois par jour, même quand DomoTech est fermé.", autoCheck) { vm.setAutoCheck(it) }
            SwitchRow("Installer automatiquement en Wi-Fi",
                "Les mises à jour des applis installées depuis DomoTech s'installent seules. Les autres sont signalées par une notification.",
                autoInstall && autoCheck, enabled = autoCheck) { vm.prefs.setAutoInstall(it) }
            SwitchRow("Garder l'écran allumé pendant les installations",
                "Comme un GPS : l'écran ne s'éteint pas tant qu'une appli se télécharge ou s'installe, pour qu'Android puisse demander l'installation tout de suite.",
                keepOn) { vm.prefs.setKeepScreenOn(it) }
            CardRow {
                Text("Téléchargements simultanés", Modifier.weight(1f).padding(end = 8.dp))
                Stepper("$downloads", "Moins de téléchargements", "Plus de téléchargements", downloads > 1, { vm.prefs.setDownloads(downloads - 1) }, { vm.prefs.setDownloads(downloads + 1) }, downloads < 6)
            }
        }
        Footnote("Plusieurs applis se téléchargent en même temps ; Android les installe ensuite une par une.")

        GroupLabel("Délai entre deux vérifications")
        Segmented(listOf(0 to "Aucun", 5 to "5 s", 10 to "10 s", 15 to "15 s"), cooldown) { vm.prefs.setCooldown(it) }
        Footnote("Évite de vérifier trop souvent à la main : GitHub limite à 60 demandes par heure sans compte.")
    }
}
