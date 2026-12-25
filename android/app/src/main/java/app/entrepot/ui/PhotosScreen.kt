package app.entrepot.ui

import android.content.Intent
import android.util.LruCache
import android.util.Size
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.CloudDone
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.material.icons.rounded.Close
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.entrepot.EntrepotApp
import app.entrepot.data.ComputerState
import app.entrepot.data.Photo
import app.entrepot.data.PhotoLibrary
import app.entrepot.work.SyncWorker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Vignettes déjà lues (galerie du téléphone), gardées le temps que l'appli tourne. */
private object Thumbs {
    /** Au plus 48 Mo d'images ; la clé change quand la photo est modifiée (recadrée…). */
    val cache = object : LruCache<String, ImageBitmap>(48 shl 20) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
}

/** Ce que l'ordinateur choisi a, photo par photo. */
private enum class Where { THERE, QUEUED, NOT_THERE }

/**
 * Onglet Photos : la galerie du téléphone (Photos ou Vidéos), avec, pour chacune, si l'ordinateur l'a.
 * On en choisit quelques-unes pour les envoyer ou les renvoyer (même si l'envoi automatique est coupé).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PhotosScreen(app: EntrepotApp, onSettings: () -> Unit) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    val computers by store.computers.collectAsStateWithLifecycle()
    val states by app.sync.states.collectAsStateWithLifecycle()
    val revision by store.revision.collectAsStateWithLifecycle()
    var videos by rememberSaveable { mutableStateOf(false) }
    var onlyMissing by rememberSaveable { mutableStateOf(false) }
    var targetFp by rememberSaveable { mutableStateOf<String?>(null) }
    val target = computers.firstOrNull { it.fingerprint == targetFp } ?: computers.firstOrNull()
    var refresh by remember { mutableIntStateOf(0) }
    var all by remember { mutableStateOf<List<Photo>?>(null) }
    var names by remember { mutableStateOf<Map<Long, String>>(emptyMap()) }
    /** Noms que l'ordinateur a vraiment (null : pas joint, on se fie à ce que le téléphone a noté). */
    var there by remember { mutableStateOf<Set<String>?>(null) }
    var checking by remember { mutableStateOf(false) }
    var sent by remember { mutableStateOf<Set<String>>(emptySet()) }
    var queued by remember { mutableStateOf<Set<String>>(emptySet()) }
    var selected by remember { mutableStateOf<Set<Long>>(emptySet()) }
    val hasKey = remember(revision, refresh) { app.secret.photoKey != null }
    val canRead = remember(revision, refresh) { PhotoLibrary.canRead(context) || PhotoLibrary.partial(context) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { refresh++ }
    androidx.lifecycle.compose.LifecycleResumeEffect(Unit) { refresh++; onPauseOrDispose { } }
    val sending = states.values.any { it is ComputerState.Sending && it.what.startsWith("Photos") }

    // La galerie du téléphone
    LaunchedEffect(refresh, canRead) {
        withContext(Dispatchers.IO) {
            val list = PhotoLibrary.list(context)
            names = PhotoLibrary.uploadNames(list)
            all = list
        }
    }
    // Ce que le téléphone a noté (relu pendant un envoi : les photos passent « sur l'ordinateur »)
    LaunchedEffect(refresh, target?.fingerprint, sending) {
        val fp = target?.fingerprint ?: return@LaunchedEffect
        while (true) {
            withContext(Dispatchers.IO) { sent = PhotoLibrary.sent(context, fp); queued = PhotoLibrary.chosen(context, fp) }
            if (!sending) break
            kotlinx.coroutines.delay(3000)
        }
    }
    // Ce que l'ordinateur a vraiment (photos effacées là-bas comprises)
    LaunchedEffect(refresh, target?.fingerprint, sending) {
        val t = target ?: return@LaunchedEffect
        if (sending) return@LaunchedEffect
        checking = true
        there = app.sync.photosOn(t)
        checking = false
    }

    // Calculé une fois par changement, pas à chaque photo touchée ni à chaque image du défilement
    val places = remember(all, names, there, sent, queued) {
        all.orEmpty().associate { p ->
            p.id to when {
                p.key in queued -> Where.QUEUED
                there?.let { (names[p.id] ?: p.name).lowercase() in it } ?: (p.key in sent) -> Where.THERE
                else -> Where.NOT_THERE
            }
        }
    }
    fun where(p: Photo): Where = places[p.id] ?: Where.NOT_THERE

    val list = all
    val ofKind = remember(list, videos) { list?.filter { it.video == videos }.orEmpty() }
    val shown = remember(ofKind, onlyMissing, places) { if (onlyMissing) ofKind.filter { where(it) == Where.NOT_THERE } else ofKind }

    val grid = rememberLazyGridState()
    val far by remember { androidx.compose.runtime.derivedStateOf { grid.firstVisibleItemIndex > 0 || grid.firstVisibleItemScrollOffset > 130 } }
    val chosen = list?.filter { it.id in selected }.orEmpty()
    val sendBar = chosen.isNotEmpty() && target != null
    val bottom = LocalBottomPad.current
    val whole: (androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope.() -> GridItemSpan) = { GridItemSpan(maxLineSpan) }

    Box(Modifier.fillMaxSize()) {
        LazyVerticalGrid(
            GridCells.Adaptive(104.dp), Modifier.fillMaxSize(), state = grid,
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = bottom + if (sendBar) 88.dp else 0.dp),
            horizontalArrangement = Arrangement.spacedBy(3.dp), verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            item(key = "titre", span = whole) {
                ScreenTitle("Photos", side = 16.dp) {
                    IconButton(onClick = { refresh++ }, enabled = !checking) {
                        if (checking || list == null) CircularProgressIndicator(strokeWidth = 2.5.dp) else Icon(Icons.Rounded.Refresh, "Actualiser")
                    }
                }
            }
            item(key = "choix", span = whole) {
                Column(Modifier.padding(bottom = 7.dp)) {
                    Segmented(listOf(false to "Photos", true to "Vidéos").map { (v, label) -> v to label + (list?.count { it.video == v }?.let { " · $it" } ?: "") }, videos) { videos = it }

                    // Ce qui manque avant de pouvoir envoyer
                    Column(Modifier.padding(top = 12.dp)) {
                        when {
                            !canRead -> Notice("DomoTech a besoin de voir la galerie pour afficher les photos et les envoyer. Il ne les modifie ni ne les efface jamais.", "Autoriser l'accès aux photos") { ask.launch(PhotoLibrary.permissions()) }
                            target == null -> Notice("Jumelle d'abord un ordinateur (onglet Envois) : c'est lui qui reçoit les photos.", null) {}
                            !hasKey -> Notice("Choisis d'abord le mot de passe des photos : elles sont chiffrées sur le téléphone avant de partir, et seul ce mot de passe permet de les voir sur l'ordinateur.", "Choisir le mot de passe") { onSettings() }
                        }
                        if (!canRead || target == null || !hasKey) Spacer(Modifier.height(8.dp))
                    }
                    if (canRead) {
                        // Ordinateur qui reçoit (s'il y en a plusieurs)
                        if (computers.size > 1) {
                            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                computers.forEach { co ->
                                    FilterChip(selected = co.fingerprint == target?.fingerprint, onClick = { targetFp = co.fingerprint; there = null },
                                        label = { Text(co.name, maxLines = 1) })
                                }
                            }
                        }
                        if (target != null && list != null) {
                            val onComputer = ofKind.count { where(it) == Where.THERE }
                            val waiting = ofKind.count { where(it) == Where.QUEUED }
                            Small(
                                buildString {
                                    append("$onComputer sur ${ofKind.size} sur ${target.name}")
                                    if (waiting > 0) append(" · $waiting en attente d'envoi")
                                    append(if (there == null && !checking) " (d'après le téléphone : ordinateur pas joint)" else "")
                                },
                                Modifier.padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 4.dp),
                            )
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilterChip(selected = !onlyMissing, onClick = { onlyMissing = false }, label = { Text("Toutes") })
                                FilterChip(selected = onlyMissing, onClick = { onlyMissing = true }, label = { Text("Pas sur l'ordinateur") })
                            }
                            val allShown = selected.isNotEmpty() && shown.all { it.id in selected }
                            if (shown.isNotEmpty()) TextButton(onClick = {
                                val ids = shown.map { it.id }.toSet()
                                selected = if (allShown) selected - ids else selected + ids
                            }) { Text(if (allShown) "Aucune" else "Tout") }
                        }
                        if (list != null && shown.isEmpty()) Text(
                            when {
                                onlyMissing -> "Tout est déjà sur l'ordinateur."
                                videos -> "Aucune vidéo dans la galerie."
                                else -> "Aucune photo dans la galerie."
                            },
                            color = c.onSurfaceVariant, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(32.dp),
                        )
                        else if (list != null) Small("Touche pour choisir · appui long pour voir en grand", Modifier.padding(start = 4.dp, top = 4.dp))
                    }
                }
            }
            if (canRead) items(shown, key = { it.id * 2 + if (it.video) 1 else 0 }) { p ->
                Tile(p, p.id in selected, where(p),
                    onClick = { selected = if (p.id in selected) selected - p.id else selected + p.id },
                    onLongClick = {
                        // Appui long : ouvrir dans la galerie du téléphone, pour la voir en grand
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(p.uri, if (p.video) "video/*" else "image/*")
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                        }
                    })
            }
        }
        MiniBar("Photos", far)

        // Barre d'envoi, posée au-dessus des onglets
        if (canRead && sendBar) {
            val shape = RoundedCornerShape(30.dp)
            Row(Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, end = 12.dp, bottom = bottom - 8.dp).widthIn(max = 520.dp).fillMaxWidth()
                .shadow(14.dp, shape).background(if (isDark()) c.surfaceContainerHigh else c.surfaceContainerLowest, shape)
                .pointerInput(Unit) { detectTapGestures { } }   // ne laisse pas passer l'appui vers les photos dessous
                .padding(start = 6.dp, end = 8.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { selected = emptySet() }) { Icon(Icons.Rounded.Close, "Annuler", tint = c.onSurfaceVariant) }
                Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                    Text("${chosen.size} choisie${if (chosen.size > 1) "s" else ""}", fontWeight = FontWeight.SemiBold)
                    val again = chosen.count { where(it) == Where.THERE }
                    if (again > 0) Small("dont $again déjà sur l'ordinateur (renvoyée${if (again > 1) "s" else ""})")
                }
                Button(enabled = hasKey, onClick = {
                    val keys = chosen.map { it.key }
                    PhotoLibrary.choose(context, target.fingerprint, keys)
                    SyncWorker.photosNow(context)
                    queued = queued + keys
                    selected = emptySet()
                    Toast.makeText(context, "${keys.size} vers ${target.name} : dès que le téléphone est sur le Wi-Fi, même appli fermée.", Toast.LENGTH_LONG).show()
                }) {
                    Text(if (chosen.all { where(it) == Where.THERE }) "Renvoyer" else "Envoyer")
                }
            }
        }
    }
}

@Composable
private fun Notice(text: String, button: String?, onClick: () -> Unit) {
    Card {
        Text(text, fontSize = 15.sp, lineHeight = 20.sp)
        if (button != null) OutlinedButton(onClick = onClick, modifier = Modifier.fillMaxWidth().padding(top = 12.dp)) { Text(button) }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Tile(p: Photo, selected: Boolean, where: Where, onClick: () -> Unit, onLongClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    val bmp by produceState(Thumbs.cache.get(p.key), p.key) {
        if (value == null) value = withContext(Dispatchers.IO) {
            runCatching { context.contentResolver.loadThumbnail(p.uri, Size(256, 256), null).asImageBitmap() }.getOrNull()
                ?.also { Thumbs.cache.put(p.key, it) }
        }
    }
    val shape = RoundedCornerShape(12.dp)
    Box(
        Modifier.aspectRatio(1f).clip(shape).background(c.surfaceContainerHighest)
            .then(if (selected) Modifier.border(3.dp, c.primary, shape) else Modifier)
            .semantics { this.selected = selected; contentDescription = (if (p.video) "Vidéo " else "Photo ") + p.name }
            .combinedClickable(onClick = onClick, onLongClick = onLongClick),
    ) {
        bmp?.let { Image(it, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().then(if (selected) Modifier.padding(3.dp).clip(RoundedCornerShape(9.dp)) else Modifier)) }
        if (p.video) Icon(Icons.Rounded.PlayArrow, null, tint = Color.White,
            modifier = Modifier.align(Alignment.Center).size(30.dp).background(Color.Black.copy(alpha = 0.4f), CircleShape).padding(3.dp))
        // État sur l'ordinateur
        val (icon, tint) = when (where) {
            Where.THERE -> Icons.Rounded.CloudDone to Color(0xFF4CC27D)
            Where.QUEUED -> Icons.Rounded.Schedule to Color(0xFFE8B33C)
            Where.NOT_THERE -> null to Color.Transparent
        }
        if (icon != null) Badge(icon, tint, Modifier.align(Alignment.BottomEnd).padding(5.dp))
        if (selected) Icon(Icons.Rounded.CheckCircle, "Choisie", tint = c.primary,
            modifier = Modifier.align(Alignment.TopStart).padding(5.dp).size(24.dp).background(Color.White, CircleShape))
    }
}

@Composable
private fun Badge(icon: ImageVector, tint: Color, modifier: Modifier) {
    Box(modifier.size(22.dp).background(Color.Black.copy(alpha = 0.55f), CircleShape), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = tint, modifier = Modifier.size(15.dp))
    }
}
