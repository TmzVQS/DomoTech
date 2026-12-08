package app.entrepot

import androidx.lifecycle.repeatOnLifecycle
import app.entrepot.apps.ui.AppsScreen
import app.entrepot.apps.ui.AppsSettings
import app.entrepot.apps.ui.MainViewModel as AppsViewModel
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRail
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.material3.Text
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.Icon
import androidx.compose.material.icons.rounded.Insights
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.CloudSync
import androidx.compose.material.icons.Icons
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.material3.Surface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import app.entrepot.data.Computer
import app.entrepot.ui.DarkColors
import app.entrepot.ui.HomeScreen
import app.entrepot.ui.PhotosScreen
import app.entrepot.ui.LightColors
import app.entrepot.work.SyncWorker
import app.entrepot.ui.JournalScreen
import app.entrepot.ui.Onboarding
import app.entrepot.ui.SettingsScreen
import app.entrepot.ui.StatsScreen
import app.entrepot.ui.rememberStatsNav

class MainActivity : ComponentActivity() {
    override fun onStart() { super.onStart(); (application as EntrepotApp).updater.onAppVisible() }
    override fun onStop() { super.onStop(); (application as EntrepotApp).updater.onAppHidden(); wasStopped = true }

    private var wasStopped = false

    override fun onResume() {
        super.onResume()
        // Retour dans l'appli (écran rallumé) : la demande d'installation d'Android restée en attente est réaffichée
        if (wasStopped) { wasStopped = false; (application as EntrepotApp).installer.resumePending() }
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        handleLink(intent)
    }

    /** Lien `entrepot://jumeler?…` : jumelage direct avec l'ordinateur. */
    private fun handleLink(intent: android.content.Intent?) {
        val text = intent?.dataString ?: return
        val app = application as EntrepotApp
        val c = Computer.parse(text) ?: return
        app.store.addComputer(c)
        app.store.log("Jumelé avec ${c.name}")
        app.sync.let { s -> lifecycleScope.launch { s.check(c) } }
        if (app.store.onboarded) SyncWorker.now(app)
        intent.data = null
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val app = application as EntrepotApp
        handleLink(intent)
        // Écran allumé tant qu'une appli se télécharge ou s'installe (comme un GPS), puis libre de s'éteindre :
        // s'il s'éteignait, Android ne pourrait pas afficher la demande d'installation.
        lifecycleScope.launch {
            repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
                kotlinx.coroutines.flow.combine(app.installer.tasks, app.prefs.keepScreenOn) { t, keep -> keep && t.isNotEmpty() }.collect { on ->
                    if (on) window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    else window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
            }
        }
        setContent {
            val dark = isSystemInDarkTheme()
            val scheme = if (dark) DarkColors else LightColors
            MaterialTheme(colorScheme = scheme) {
                Surface(Modifier.fillMaxSize(), color = scheme.background) {
                    Box(Modifier.safeDrawingPadding()) {
                        val revision by app.store.revision.collectAsStateWithLifecycle()
                        val computer by app.store.computer.collectAsStateWithLifecycle()
                        var screen by rememberSaveable { mutableStateOf("accueil") }
                        var tab by rememberSaveable { mutableStateOf("apps") }
                        val statsNav = rememberStatsNav()
                        @Suppress("UNUSED_EXPRESSION") revision
                        BackHandler(enabled = screen != "accueil" || tab != "apps") { if (screen != "accueil") screen = "accueil" else tab = "apps" }
                        val appsVm: AppsViewModel = androidx.lifecycle.viewmodel.compose.viewModel()
                        when (screen) {
                            "reglages" -> SettingsScreen(app, onBack = { screen = "accueil" })
                            "reglages-applis" -> AppsSettings(appsVm) { screen = "accueil" }
                            "journal" -> JournalScreen(app, onBack = { screen = "accueil" })
                            else -> BoxWithConstraints(Modifier.fillMaxSize()) {
                                val content: @Composable () -> Unit = {
                                    if (tab == "apps") AppsScreen(appsVm, onSettings = { screen = "reglages-applis" })
                                    else if (tab == "stats") StatsScreen(app, statsNav)
                                    else if (tab == "photos") PhotosScreen(app, onSettings = { screen = "reglages" })
                                    else if (computer == null || !app.store.onboarded) Onboarding(app) { screen = "accueil" }
                                    else HomeScreen(app, onSettings = { screen = "reglages" }, onJournal = { screen = "journal" })
                                }
                                if (maxWidth > maxHeight) {
                                    // À l'horizontale : onglets sur le côté, toute la hauteur pour le contenu
                                    Row(Modifier.fillMaxSize()) {
                                        NavigationRail(containerColor = scheme.surfaceContainer, windowInsets = WindowInsets(0)) {
                                            NavigationRailItem(selected = tab == "apps", onClick = { tab = "apps" },
                                                icon = { Icon(Icons.Rounded.Apps, null) }, label = { Text("Apps") })
                                            NavigationRailItem(selected = tab == "envois", onClick = { tab = "envois" },
                                                icon = { Icon(Icons.Rounded.CloudSync, null) }, label = { Text("Envois") })
                                            NavigationRailItem(selected = tab == "photos", onClick = { tab = "photos" },
                                                icon = { Icon(Icons.Rounded.PhotoLibrary, null) }, label = { Text("Photos") })
                                            NavigationRailItem(selected = tab == "stats", onClick = { tab = "stats" },
                                                icon = { Icon(Icons.Rounded.Insights, null) }, label = { Text("Statistiques") })
                                        }
                                        Box(Modifier.weight(1f)) { content() }
                                    }
                                } else Column(Modifier.fillMaxSize()) {
                                    Box(Modifier.weight(1f)) { content() }
                                    NavigationBar(containerColor = scheme.surfaceContainer, windowInsets = WindowInsets(0)) {
                                        NavigationBarItem(selected = tab == "apps", onClick = { tab = "apps" },
                                                icon = { Icon(Icons.Rounded.Apps, null) }, label = { Text("Apps") })
                                            NavigationBarItem(selected = tab == "envois", onClick = { tab = "envois" },
                                            icon = { Icon(Icons.Rounded.CloudSync, null) }, label = { Text("Envois") })
                                        NavigationBarItem(selected = tab == "photos", onClick = { tab = "photos" },
                                            icon = { Icon(Icons.Rounded.PhotoLibrary, null) }, label = { Text("Photos") })
                                        NavigationBarItem(selected = tab == "stats", onClick = { tab = "stats" },
                                            icon = { Icon(Icons.Rounded.Insights, null) }, label = { Text("Statistiques") })
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
