package app.entrepot.ui

import androidx.compose.material3.LinearProgressIndicator
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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

    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Lock, null, tint = c.primary)
            Spacer(Modifier.width(10.dp))
            Text("Copie chiffrée sur l'ordinateur", fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
        }
        Text("Les photos et vidéos de la galerie sont chiffrées ici, sur le téléphone, avec ton mot de passe, puis envoyées par le Wi-Fi. " +
            "Sur l'ordinateur, personne ne peut les voir sans ce mot de passe. Sur l'ordinateur, DomoTech les affiche quand tu donnes ce mot de passe (page « Photos »). L'onglet Photos permet aussi d'en choisir quelques-unes à envoyer ou renvoyer.",
            fontSize = 13.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp, bottom = 8.dp))

        // 1. Mot de passe
        if (!hasKey || editing) {
            Text(if (hasKey) "Nouveau mot de passe" else "1. Choisis un mot de passe", fontWeight = FontWeight.Medium)
            Text("Note-le dans ton gestionnaire de mots de passe : sans lui, personne (pas même toi) ne pourra voir les photos sur l'ordinateur." +
                if (hasKey) " Les photos déjà envoyées gardent l'ancien mot de passe." else "",
                fontSize = 12.5.sp, color = c.onSurfaceVariant)
            val pwOptions = KeyboardOptions(keyboardType = KeyboardType.Password)
            OutlinedTextField(pw, { pw = it }, label = { Text("Mot de passe (8 caractères ou plus)") }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(), keyboardOptions = pwOptions, modifier = Modifier.fillMaxWidth().padding(top = 6.dp))
            OutlinedTextField(pw2, { pw2 = it }, label = { Text("Le même, une seconde fois") }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(), keyboardOptions = pwOptions, modifier = Modifier.fillMaxWidth(),
                supportingText = { if (pw2.isNotEmpty() && pw2 != pw) Text("Les deux ne sont pas identiques") })
            Row {
                Button(enabled = !busy && pw.length >= 8 && pw == pw2, onClick = {
                    busy = true
                    scope.launch {
                        val key = withContext(Dispatchers.Default) { PhotoCrypto.derive(pw) }
                        app.secret.photoKey = key
                        pw = ""; pw2 = ""; editing = false; busy = false
                        store.log("Photos : mot de passe enregistré")
                        refresh++
                    }
                }) { Text(if (busy) "Un instant…" else "Enregistrer le mot de passe") }
                if (hasKey) TextButton(onClick = { editing = false; pw = ""; pw2 = "" }) { Text("Annuler") }
            }
            if (!hasKey) return@Card
            HorizontalDivider(color = c.outlineVariant, modifier = Modifier.padding(vertical = 10.dp))
        }

        // 2. Accès à la galerie
        if (!canRead) {
            Text(if (partial) "Seules les photos que tu as choisies sont envoyées" else "2. Autorise l'accès aux photos", fontWeight = FontWeight.Medium)
            Text(if (partial) "Pour tout envoyer, autorise l'accès à « toutes les photos »." else "DomoTech lit les photos et vidéos pour les envoyer. Il ne les modifie ni ne les efface jamais.",
                fontSize = 12.5.sp, color = c.onSurfaceVariant)
            OutlinedButton(onClick = { ask.launch(PhotoLibrary.permissions()) }, shape = RoundedCornerShape(12.dp), modifier = Modifier.padding(top = 6.dp)) {
                Text(if (partial) "Autoriser toutes les photos" else "Autoriser l'accès aux photos")
            }
            HorizontalDivider(color = c.outlineVariant, modifier = Modifier.padding(vertical = 10.dp))
        }

        // 3. Envoi
        fun toggle(on: Boolean) {
            store.photosOn = on
            PhotoWatch.watch(context)
            if (on) { SyncWorker.schedule(context); SyncWorker.now(context) }
        }
        val usable = canRead || partial
        Row(Modifier.fillMaxWidth().clickable(enabled = usable) { toggle(!store.photosOn) }, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Envoyer les photos et vidéos", fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
                Text(when {
                    !store.photosOn -> total?.let { "$it photo${if (it > 1) "s" else ""} et vidéo${if (it > 1) "s" else ""} dans la galerie" } ?: ""
                    left == null -> "…"
                    left == 0 -> "Tout est sur l'ordinateur."
                    else -> "$left à envoyer (les plus récentes d'abord)"
                }, fontSize = 12.5.sp, color = c.onSurfaceVariant)
            }
            Switch(store.photosOn, { toggle(it) }, enabled = usable)
        }
        if (store.photosOn) {
            Spacer(Modifier.height(6.dp))
            Row(Modifier.fillMaxWidth().clickable { store.photosInstant = !store.photosInstant; PhotoWatch.watch(context) }, verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Dès qu'une photo est prise", fontSize = 15.5.sp)
                    Text(if (store.photosInstant) "Envoyée quelques minutes après, dès que le téléphone est sur le Wi-Fi."
                        else "Avec les sauvegardes, selon « Quand envoyer ».", fontSize = 12.5.sp, color = c.onSurfaceVariant)
                }
                Switch(store.photosInstant, { store.photosInstant = it; PhotoWatch.watch(context) })
            }
            Text("La première fois, toute la galerie part : cela peut prendre du temps (laisse le téléphone branché sur le Wi-Fi la nuit). " +
                "Les vidéos sont aussi envoyées. Rien n'est jamais effacé du téléphone.",
                fontSize = 12.5.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
        }
        if (hasKey && !editing) TextButton(onClick = { editing = true }) { Text("Changer le mot de passe des photos") }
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
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Lock, null, tint = c.primary)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text("Photos et vidéos", fontWeight = FontWeight.Medium, fontSize = 16.sp)
                val t = total; val l = left
                Text(when {
                    !store.photosOn -> "Pas envoyées : à activer dans Réglages"
                    t == null || l == null -> "…"
                    l == 0 -> "Toutes envoyées ($t), chiffrées"
                    else -> "${t - l} envoyée${if (t - l > 1) "s" else ""} sur $t · $l à envoyer"
                }, fontSize = 13.5.sp, color = c.onSurfaceVariant)
            }
            if (!store.photosOn) TextButton(onClick = onSettings) { Text("Activer") }
        }
        val t = total; val l = left
        if (store.photosOn && t != null && l != null && t > 0) {
            LinearProgressIndicator({ (t - l) / t.toFloat() }, Modifier.fillMaxWidth().padding(top = 10.dp))
            if (l > 0) Button(onClick = { SyncWorker.photosNow(context) }, enabled = !sending, shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth().padding(top = 10.dp)) {
                Text(if (sending) "Envoi en cours… (continue même appli fermée)" else "Envoyer les photos maintenant")
            }
            // Photos effacées sur l'ordinateur : l'ordinateur dit ce qu'il a, le téléphone renvoie le reste
            if (app.secret.photoKey != null) TextButton(enabled = !sending, modifier = Modifier.padding(top = 4.dp), onClick = {
                PhotoLibrary.requestRecheck(context, store.computers.value.map { it.fingerprint })
                SyncWorker.photosNow(context)
                android.widget.Toast.makeText(context, "L'ordinateur va dire quelles photos il n'a plus ; elles seront renvoyées.", android.widget.Toast.LENGTH_LONG).show()
            }) { Text("Renvoyer celles effacées de l'ordinateur") }
        }
    }
}
