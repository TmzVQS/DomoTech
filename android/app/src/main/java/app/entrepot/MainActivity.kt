package app.entrepot

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import app.entrepot.apps.ui.AppsScreen
import app.entrepot.apps.ui.AppsSettings
import app.entrepot.apps.ui.MainViewModel as AppsViewModel
import app.entrepot.data.Computer
import app.entrepot.ui.*
import app.entrepot.work.SyncWorker
import kotlinx.coroutines.launch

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
            val theme by app.store.theme.collectAsStateWithLifecycle()
            val dark = when (theme) { "clair" -> false; "sombre" -> true; else -> isSystemInDarkTheme() }
            LaunchedEffect(dark) {
                val clear = android.graphics.Color.TRANSPARENT
                val bars = androidx.activity.SystemBarStyle.auto(clear, clear) { dark }
                enableEdgeToEdge(bars, bars)
            }
            MaterialTheme(colorScheme = if (dark) DarkColors else LightColors, typography = DomoType) { Root(app) }
        }
    }
}

/** Où l'on est : la profondeur (pour le sens du glissement), l'écran ouvert, l'onglet dessous. */
private class Place(val depth: Int, val screen: String?, val tab: Tab) {
    val key: String = screen?.let { "s$depth:$it" } ?: "tab:$tab"
    override fun equals(other: Any?) = other is Place && other.key == key
    override fun hashCode() = key.hashCode()
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Root(app: EntrepotApp) {
    val revision by app.store.revision.collectAsStateWithLifecycle()
    val computer by app.store.computer.collectAsStateWithLifecycle()
    /** Écrans ouverts par-dessus l'onglet, du plus ancien au plus récent (« reglages/reglages.photos »). */
    var path by rememberSaveable { mutableStateOf("") }
    var tabId by rememberSaveable { mutableStateOf(Tab.APPS.id) }
    val tab = Tab.byId(tabId)
    val stack = path.split('/').filter { it.isNotEmpty() }
    val statsNav = rememberStatsNav()
    @Suppress("UNUSED_EXPRESSION") revision
    fun open(screen: String) { if (screen !in path.split('/')) path = if (path.isEmpty()) screen else "$path/$screen" }
    /** Ferme [screen] ; sans effet s'il est déjà en train de partir (deux appuis rapides). */
    fun close(screen: String) { if (path.substringAfterLast('/') == screen) path = path.substringBeforeLast('/', "") }
    BackHandler(enabled = stack.isNotEmpty() || tab != Tab.APPS) { if (stack.isNotEmpty()) close(stack.last()) else tabId = Tab.APPS.id }
    val appsVm: AppsViewModel = androidx.lifecycle.viewmodel.compose.viewModel()
    val holder = rememberSaveableStateHolder()
    val c = MaterialTheme.colorScheme
    val behind = rememberGraphicsLayer()
    val nav = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val typing = WindowInsets.isImeVisible
    CompositionLocalProvider(LocalContentColor provides c.onBackground) {
        BoxWithConstraints(Modifier.fillMaxSize().background(c.background).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
            val wide = maxWidth >= 840.dp
            val root = stack.isEmpty()
            Row(Modifier.fillMaxSize()) {
                if (wide) SideTabs(tab) { path = ""; tabId = it.id }
                Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.TopCenter) {
                    // Un écran ouvert arrive de la droite et repart par là, comme une feuille posée sur l'autre
                    AnimatedContent(Place(stack.size, stack.lastOrNull(), tab), Modifier.fillMaxSize().then(if (root && !wide) Modifier.glassSource(behind) else Modifier), contentKey = { it.key }, label = "écran", transitionSpec = {
                        val t = tween<IntOffset>(320, easing = SoftCurve)
                        when {
                            targetState.depth > initialState.depth -> (slideInHorizontally(t) { it } togetherWith slideOutHorizontally(t) { -it / 4 }).apply { targetContentZIndex = 1f }
                            targetState.depth < initialState.depth -> (slideInHorizontally(t) { -it / 4 } togetherWith slideOutHorizontally(t) { it }).apply { targetContentZIndex = -1f }
                            else -> EnterTransition.None togetherWith ExitTransition.None
                        }.using(null)
                    }) { place ->
                        val s = place.screen
                        CompositionLocalProvider(LocalBottomPad provides if (s == null && !wide) nav + 88.dp else nav + 24.dp) {
                            // Grand écran : contenu centré, pas plus large qu'un grand téléphone
                            Box(Modifier.fillMaxSize().background(c.background), contentAlignment = Alignment.TopCenter) {
                                Box(Modifier.widthIn(max = 720.dp).fillMaxSize().then(if (s == null) Modifier.statusBarsPadding() else Modifier).imePadding()) {
                                    // Chaque onglet garde son état (choix, défilement) quand on y revient
                                    holder.SaveableStateProvider(place.key) {
                                        when {
                                            s == "journal" -> JournalScreen(app, onBack = { close(s) })
                                            s == "reglages-applis" || s == "reglages.applis" -> AppsSettings(appsVm) { close(s) }
                                            s != null -> SettingsScreen(app, s.substringAfter('.', "").ifEmpty { null }, onOpen = { open("reglages.$it") }, onBack = { close(s) })
                                            place.tab == Tab.APPS -> AppsScreen(appsVm, onSettings = { open("reglages-applis") })
                                            place.tab == Tab.STATS -> StatsScreen(app, statsNav)
                                            place.tab == Tab.PHOTOS -> PhotosScreen(app, onSettings = { open("reglages") })
                                            computer == null || !app.store.onboarded -> Onboarding(app, onSettings = { open("reglages") }) {}
                                            else -> HomeScreen(app, onSettings = { open("reglages") }, onJournal = { open("journal") })
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if (root && !wide && !typing) FloatingTabs(tab, behind, Modifier.align(Alignment.BottomCenter).padding(bottom = maxOf(nav, 10.dp))) { tabId = it.id }
        }
    }
}
