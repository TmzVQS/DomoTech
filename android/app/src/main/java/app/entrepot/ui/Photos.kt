package app.entrepot.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.entrepot.EntrepotApp
import app.entrepot.data.PhotoCrypto
import app.entrepot.data.PhotoLibrary
import app.entrepot.work.PhotoWatch
import app.entrepot.work.SyncWorker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Réglages › Photos et vidéos : mot de passe, accès à la galerie, envoi. */
@Composable
fun PhotosCard(app: EntrepotApp) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val revision by store.revision.collectAsStateWithLifecycle()
    var refresh by remember { mutableIntStateOf(0) }
    val hasKey = remember(revision, refresh) { app.secret.photoKey != null }
    val canRead = remember(revision, refresh) { PhotoLibrary.canRead(context) }
    val partial = remember(revision, refresh) { PhotoLibrary.partial(context) }
    var editing by remember { mutableStateOf(false) }
    var pw by remember { mutableStateOf("") }
    var pw2 by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var left by remember { mutableStateOf<Int?>(null) }
    var total by remember { mutableStateOf<Int?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { refresh++ }
    androidx.lifecycle.compose.LifecycleResumeEffect(Unit) { refresh++; onPauseOrDispose { } }
    LaunchedEffect(revision, refresh, hasKey, canRead) {
        withContext(Dispatchers.IO) {
            total = PhotoLibrary.list(context).size
            left = app.sync.photosLeft()
        }
    }

    // 1. Mot de passe
    if (!hasKey || editing) {
        Card {
            Text(if (hasKey) "Nouveau mot de passe" else "1. Choisis un mot de passe", fontSize = 18.sp, lineHeight = 24.sp, fontWeight = FontWeight.Bold)
            Text("Note-le dans ton gestionnaire de mots de passe : sans lui, personne (pas même toi) ne pourra voir les photos sur l'ordinateur." +
                if (hasKey) " Les photos déjà envoyées gardent l'ancien mot de passe." else "",
                fontSize = 15.sp, lineHeight = 20.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 4.dp))
            val pwOptions = KeyboardOptions(keyboardType = KeyboardType.Password)
            OutlinedTextField(pw, { pw = it }, label = { Text("Mot de passe (8 caractères ou plus)") }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(), keyboardOptions = pwOptions, modifier = Modifier.fillMaxWidth().padding(top = 6.dp))
            OutlinedTextField(pw2, { pw2 = it }, label = { Text("Le même, une seconde fois") }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(), keyboardOptions = pwOptions, modifier = Modifier.fillMaxWidth(),
                supportingText = if (pw2.isNotEmpty() && pw2 != pw) ({ Text("Les deux ne sont pas identiques") }) else null)
            Button(enabled = !busy && pw.length >= 8 && pw == pw2, modifier = Modifier.fillMaxWidth().padding(top = 14.dp), onClick = {
                busy = true
                scope.launch {
                    val key = withContext(Dispatchers.Default) { PhotoCrypto.derive(pw) }
                    app.secret.photoKey = key
                    pw = ""; pw2 = ""; editing = false; busy = false
                    store.log("Photos : mot de passe enregistré")
                    refresh++
                }
            }) { Text(if (busy) "Un instant…" else "Enregistrer le mot de passe") }
            if (hasKey) TextButton(onClick = { editing = false; pw = ""; pw2 = "" }, modifier = Modifier.padding(top = 8.dp).align(Alignment.CenterHorizontally)) { Text("Annuler") }
        }
        Spacer(Modifier.height(12.dp))
    }

    // 2. Accès à la galerie
    if (hasKey && !canRead) {
        Card {
            Text(if (partial) "Seules les photos que tu as choisies sont envoyées" else "2. Autorise l'accès aux photos", fontSize = 18.sp, lineHeight = 24.sp, fontWeight = FontWeight.Bold)
            Text(if (partial) "Pour tout envoyer, autorise l'accès à « toutes les photos »." else "DomoTech lit les photos et vidéos pour les envoyer. Il ne les modifie ni ne les efface jamais.",
                fontSize = 15.sp, lineHeight = 20.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 4.dp))
            OutlinedButton(onClick = { ask.launch(PhotoLibrary.permissions()) }, modifier = Modifier.fillMaxWidth().padding(top = 14.dp)) {
                Text(if (partial) "Autoriser toutes les photos" else "Autoriser l'accès aux photos")
            }
        }
        Spacer(Modifier.height(12.dp))
    }

    // 3. Envoi
    if (hasKey) {
        fun toggle(on: Boolean) {
            store.photosOn = on
            PhotoWatch.watch(context)
            if (on) { SyncWorker.schedule(context); SyncWorker.now(context) }
        }
        MenuCard(inset = 16.dp) {
            SwitchRow("Envoyer les photos et vidéos", when {
                !store.photosOn -> total?.let { "$it photo${if (it > 1) "s" else ""} et vidéo${if (it > 1) "s" else ""} dans la galerie" } ?: ""
                left == null -> "…"
                left == 0 -> "Tout est sur l'ordinateur."
                else -> "$left à envoyer (les plus récentes d'abord)"
            }, store.photosOn, enabled = canRead || partial) { toggle(it) }
            if (store.photosOn) SwitchRow("Dès qu'une photo est prise",
                if (store.photosInstant) "Envoyée quelques minutes après, dès que le téléphone est sur le Wi-Fi." else "Avec les sauvegardes, selon « Quand envoyer ».",
                store.photosInstant) { store.photosInstant = it; PhotoWatch.watch(context) }
            if (!editing) MenuRow(Icons.Rounded.Key, Tone.gray(), "Changer le mot de passe des photos") { editing = true }
        }
        if (store.photosOn) Footnote("La première fois, toute la galerie part : cela peut prendre du temps (laisse le téléphone branché sur le Wi-Fi la nuit). " +
            "Les vidéos sont aussi envoyées. Rien n'est jamais effacé du téléphone.")
    }

    GroupLabel("Copie chiffrée sur l'ordinateur")
    Card {
        Text("Les photos et vidéos de la galerie sont chiffrées ici, sur le téléphone, avec ton mot de passe, puis envoyées par le Wi-Fi. " +
            "Sur l'ordinateur, personne ne peut les voir sans ce mot de passe : DomoTech les affiche quand tu le donnes (page « Photos »). " +
            "L'onglet Photos permet aussi d'en choisir quelques-unes à envoyer ou renvoyer.", fontSize = 15.sp, lineHeight = 20.sp, color = c.onSurfaceVariant)
    }
}

/** Page Envois : où en sont les photos (envoyées, restantes) et un bouton pour les envoyer tout de suite. */
@Composable
fun PhotosStatusCard(app: EntrepotApp, onSettings: () -> Unit) {
    val store = app.store
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    val revision by store.revision.collectAsStateWithLifecycle()
    val states by app.sync.states.collectAsStateWithLifecycle()
    var total by remember { mutableStateOf<Int?>(null) }
    var left by remember { mutableStateOf<Int?>(null) }
    // Relu régulièrement pendant un envoi (le nombre restant descend)
    var back by remember { mutableIntStateOf(0) }
    androidx.lifecycle.compose.LifecycleStartEffect(Unit) { back++; onStopOrDispose { } }
    val sending = states.values.any { it is app.entrepot.data.ComputerState.Sending && it.what.startsWith("Photos") }
    LaunchedEffect(revision, sending, store.photosOn, back) {
        while (true) {
            withContext(Dispatchers.IO) { total = PhotoLibrary.list(context).size; left = app.sync.photosLeft() }
            if (!sending) break
            kotlinx.coroutines.delay(3000)
        }
    }
    val t = total; val l = left
    MenuCard(inset = 16.dp) {
        CardRow {
            IconBadge(Icons.Rounded.PhotoLibrary, Tone.berry())
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text("Photos et vidéos")
                Small(when {
                    !store.photosOn -> "Pas envoyées : à activer dans Réglages"
                    t == null || l == null -> "…"
                    l == 0 -> "Toutes envoyées ($t), chiffrées"
                    else -> "${t - l} envoyée${if (t - l > 1) "s" else ""} sur $t · $l à envoyer"
                })
            }
            if (!store.photosOn) { Spacer(Modifier.width(8.dp)); TextButton(onClick = onSettings) { Text("Activer") } }
        }
        if (store.photosOn && t != null && l != null && t > 0) Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            ColorBar((t - l) / t.toFloat(), c.primary)
            if (l > 0) Button(onClick = { SyncWorker.photosNow(context) }, enabled = !sending, modifier = Modifier.fillMaxWidth().padding(top = 14.dp)) {
                Text(if (sending) "Envoi en cours… (continue même appli fermée)" else "Envoyer les photos maintenant")
            }
            // Photos effacées sur l'ordinateur : l'ordinateur dit ce qu'il a, le téléphone renvoie le reste
            if (app.secret.photoKey != null) TextButton(enabled = !sending, modifier = Modifier.padding(top = 10.dp), onClick = {
                PhotoLibrary.requestRecheck(context, store.computers.value.map { it.fingerprint })
                SyncWorker.photosNow(context)
                android.widget.Toast.makeText(context, "L'ordinateur va dire quelles photos il n'a plus ; elles seront renvoyées.", android.widget.Toast.LENGTH_LONG).show()
            }) { Text("Renvoyer celles effacées de l'ordinateur") }
        }
    }
}
