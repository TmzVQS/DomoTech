package app.entrepot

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
import androidx.compose.material3.Text
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.Icon
import androidx.compose.material.icons.rounded.Insights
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
import app.entrepot.ui.LightColors
import app.entrepot.work.SyncWorker
import app.entrepot.ui.JournalScreen
import app.entrepot.ui.Onboarding
import app.entrepot.ui.SettingsScreen
import app.entrepot.ui.StatsScreen

class MainActivity : ComponentActivity() {
    override fun onStart() { super.onStart(); (application as EntrepotApp).updater.onAppVisible() }
    override fun onStop() { super.onStop(); (application as EntrepotApp).updater.onAppHidden() }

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
        setContent {
            val dark = isSystemInDarkTheme()
            val scheme = if (dark) DarkColors else LightColors
            MaterialTheme(colorScheme = scheme) {
                Surface(Modifier.fillMaxSize(), color = scheme.background) {
                    Box(Modifier.safeDrawingPadding()) {
                        val revision by app.store.revision.collectAsStateWithLifecycle()
                        val computer by app.store.computer.collectAsStateWithLifecycle()
                        var screen by rememberSaveable { mutableStateOf("accueil") }
                        var tab by rememberSaveable { mutableStateOf("envois") }
                        @Suppress("UNUSED_EXPRESSION") revision
                        BackHandler(enabled = screen != "accueil" || tab != "envois") { if (screen != "accueil") screen = "accueil" else tab = "envois" }
                        when (screen) {
                            "reglages" -> SettingsScreen(app, onBack = { screen = "accueil" })
                            "journal" -> JournalScreen(app, onBack = { screen = "accueil" })
                            else -> Column(Modifier.fillMaxSize()) {
                                Box(Modifier.weight(1f)) {
                                    if (tab == "stats") StatsScreen(app)
                                    else if (computer == null || !app.store.onboarded) Onboarding(app) { screen = "accueil" }
                                    else HomeScreen(app, onSettings = { screen = "reglages" }, onJournal = { screen = "journal" })
                                }
                                NavigationBar(containerColor = scheme.surfaceContainer, windowInsets = WindowInsets(0)) {
                                    NavigationBarItem(selected = tab == "envois", onClick = { tab = "envois" },
                                        icon = { Icon(Icons.Rounded.CloudSync, null) }, label = { Text("Envois") })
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
