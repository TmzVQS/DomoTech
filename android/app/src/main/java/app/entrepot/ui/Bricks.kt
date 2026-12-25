package app.entrepot.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.Typography
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.launch

/*
 * L'allure commune des applis : barres avec boutons ronds, feuilles qui montent du bas,
 * petites alertes, listes groupées, interrupteurs, coches et champs. Ces briques portent les noms de celles de Material :
 * dans ce paquet, elles les remplacent partout. Ne jamais importer androidx.compose.material3.Button, AlertDialog, TopAppBar…
 */

val SoftCurve = CubicBezierEasing(.32f, .72f, 0f, 1f)

/** Textes un peu plus grands et plus serrés que ceux de Material. */
val DomoType: Typography = Typography().let { t ->
    t.copy(bodyLarge = t.bodyLarge.copy(fontSize = 17.sp, lineHeight = 23.sp, letterSpacing = (-0.012).em),
        bodyMedium = t.bodyMedium.copy(fontSize = 15.sp, lineHeight = 21.sp, letterSpacing = (-0.01).em),
        labelLarge = t.labelLarge.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.012).em))
}

/** Là où l'on se trouve : dans une barre (boutons ronds blancs), une carte (champs gris) ou les actions d'une fenêtre. */
internal val LocalInBar = compositionLocalOf { false }
internal val LocalInCard = compositionLocalOf { false }
internal enum class Actions { NONE, SHEET, ALERT, ALERT_CANCEL, ALERT_DANGER }
internal val LocalActions = compositionLocalOf { Actions.NONE }

// ---------------------------------------------------------------------- barres

/** Barre du haut : retour à gauche, titre centré, actions à droite. [clear] : posée sur une photo. */
@Composable
fun TopAppBar(title: @Composable () -> Unit, modifier: Modifier = Modifier, navigationIcon: @Composable () -> Unit = {}, actions: @Composable RowScope.() -> Unit = {}) {
    CompositionLocalProvider(LocalInBar provides true, LocalTextStyle provides LocalTextStyle.current.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)) {
        Layout(modifier = modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp), content = {
            Row { navigationIcon() }
            Box(Modifier.semantics { heading() }, contentAlignment = Alignment.Center) { title() }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { actions() }
        }) { m, cons ->
            val w = cons.maxWidth; val gap = 8.dp.roundToPx()
            val side = Constraints(maxWidth = w)
            val l = m[0].measure(side); val r = m[2].measure(side)
            val t = m[1].measure(Constraints(maxWidth = (w - l.width - r.width - 2 * gap).coerceAtLeast(0)))
            val h = maxOf(44.dp.roundToPx(), l.height, r.height, t.height)
            // Centré dans l'écran, décalé seulement s'il toucherait un bouton
            val x = ((w - t.width) / 2).coerceIn(l.width + gap, maxOf(l.width + gap, w - r.width - gap - t.width))
            layout(w, h) { l.place(0, (h - l.height) / 2); t.place(x, (h - t.height) / 2); r.place(w - r.width, (h - r.height) / 2) }
        }
    }
}

/** Petit titre qui apparaît en haut quand le grand titre est sorti de l'écran. */
@Composable
fun MiniBar(text: String, visible: Boolean) {
    val c = MaterialTheme.colorScheme
    val a by animateFloatAsState(if (visible) 1f else 0f, tween(180), label = "titre")
    if (a > 0f) Box(Modifier.fillMaxWidth().alpha(a).background(c.background.copy(alpha = .96f))
        .drawBehind { drawLine(c.outlineVariant, Offset(0f, size.height), Offset(size.width, size.height), 1f) }.height(44.dp), contentAlignment = Alignment.Center) {
        Text(text, fontWeight = FontWeight.SemiBold)
    }
}

/** Bouton icône : rond et blanc dans une barre, nu ailleurs. */
@Composable
fun IconButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable () -> Unit) {
    val c = MaterialTheme.colorScheme
    val bar = LocalInBar.current
    val src = remember { MutableInteractionSource() }
    Box(modifier.size(44.dp).press(src).then(if (bar) Modifier.shadow(3.dp, CircleShape, ambientColor = Color.Black.copy(.25f), spotColor = Color.Black.copy(.25f)).background(c.surfaceContainerLowest, CircleShape).border(.5.dp, c.outlineVariant, CircleShape) else Modifier.clip(CircleShape))
        .clip(CircleShape).clickable(src, androidx.compose.foundation.LocalIndication.current, enabled, role = Role.Button, onClick = onClick).alpha(if (enabled) 1f else .3f), contentAlignment = Alignment.Center) {
        CompositionLocalProvider(LocalInBar provides false) { Box(Modifier.size(if (bar) 22.dp else 24.dp), propagateMinConstraints = true) { content() } }
    }
}

/** Petite croix grise des listes : discrète, mais 44 dp à toucher. */
@Composable
fun SoftClose(label: String, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Box(Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick), contentAlignment = Alignment.Center) {
        Box(Modifier.size(26.dp).background(c.surfaceContainerHigh, CircleShape), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Close, label, Modifier.size(15.dp), tint = c.onSurfaceVariant) }
    }
}

/** Un peu plus petit sous le doigt. */
@Composable
internal fun Modifier.press(src: MutableInteractionSource): Modifier {
    val on by src.collectIsPressedAsState()
    val s by animateFloatAsState(if (on) .96f else 1f, spring(stiffness = Spring.StiffnessMediumLow), label = "appui")
    return this.scale(s)
}

// ---------------------------------------------------------------------- boutons

@Composable
private fun Pill(onClick: () -> Unit, modifier: Modifier, enabled: Boolean, bg: Color, fg: Color, height: Dp, pad: PaddingValues, weight: FontWeight = FontWeight.SemiBold, size: Int = 17, elevation: Dp = 0.dp, content: @Composable RowScope.() -> Unit) {
    val src = remember { MutableInteractionSource() }
    val shape = RoundedCornerShape(50)
    Row(modifier.press(src).alpha(if (enabled) 1f else .4f).then(if (elevation > 0.dp) Modifier.shadow(elevation, shape) else Modifier).clip(shape).background(bg)
        .clickable(src, androidx.compose.foundation.LocalIndication.current, enabled, role = Role.Button, onClick = onClick).heightIn(min = height).padding(pad),
        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
        CompositionLocalProvider(LocalContentColor provides fg, LocalTextStyle provides LocalTextStyle.current.copy(fontSize = size.sp, fontWeight = weight, textAlign = TextAlign.Center, lineHeight = (size + 4).sp)) { content() }
    }
}

private val PillPad = PaddingValues(horizontal = 20.dp, vertical = 8.dp)

/** Bouton principal : capsule pleine. */
@Composable
fun Button(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) {
    val c = MaterialTheme.colorScheme
    val a = LocalActions.current
    if (a != Actions.NONE) ActionButton(onClick, enabled, a, true, content)
    else Pill(onClick, modifier, enabled, c.primary, c.onPrimary, 48.dp, PillPad, content = content)
}

/** Bouton secondaire : capsule teintée. */
@Composable
fun OutlinedButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) {
    val p = MaterialTheme.colorScheme.primary
    val a = LocalActions.current
    if (a != Actions.NONE) ActionButton(onClick, enabled, a, false, content)
    else Pill(onClick, modifier, enabled, p.copy(alpha = .13f), p, 48.dp, PillPad, content = content)
}

@Composable
fun FilledTonalButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) = OutlinedButton(onClick, modifier, enabled, content)

/** Petit bouton teinté (on voit qu'on peut appuyer : jamais un simple texte coloré). */
@Composable
fun TextButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) {
    val p = MaterialTheme.colorScheme.primary
    val a = LocalActions.current
    if (a != Actions.NONE) ActionButton(onClick, enabled, a, false, content)
    else if (LocalInBar.current) Pill(onClick, modifier, enabled, p, MaterialTheme.colorScheme.onPrimary, 44.dp, PaddingValues(horizontal = 16.dp, vertical = 6.dp), size = 16, content = content)
    else Pill(onClick, modifier, enabled, p.copy(alpha = .11f), p, 40.dp, PaddingValues(horizontal = 16.dp, vertical = 6.dp), size = 15, content = content)
}

/** Bouton d'une fenêtre : toute la largeur ; la couleur dit ce qu'il fait. */
@Composable
private fun ActionButton(onClick: () -> Unit, enabled: Boolean, where: Actions, main: Boolean, content: @Composable RowScope.() -> Unit) {
    val c = MaterialTheme.colorScheme
    val (bg, fg) = when (where) {
        Actions.ALERT_CANCEL -> c.surfaceContainerHigh to c.onSurface
        Actions.ALERT_DANGER -> c.error.copy(alpha = .14f) to c.error
        else -> c.primary to c.onPrimary
    }
    Pill(onClick, Modifier.fillMaxWidth(), enabled, bg, fg, if (where == Actions.SHEET) 52.dp else 48.dp, PaddingValues(horizontal = 12.dp, vertical = 6.dp), content = content)
}

/** − et + réunis dans une capsule, avec la valeur à gauche. */
@Composable
fun Stepper(value: String, minus: String, plus: String, canLess: Boolean, onLess: () -> Unit, onMore: () -> Unit, canMore: Boolean = true) {
    val c = MaterialTheme.colorScheme
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(value, fontWeight = FontWeight.Medium, maxLines = 1)
        Spacer(Modifier.width(12.dp))
        Row(Modifier.clip(RoundedCornerShape(50)).background(c.surfaceContainerHigh).drawWithContent {
            drawContent(); drawLine(c.outlineVariant, Offset(size.width / 2, size.height * .28f), Offset(size.width / 2, size.height * .72f), 1.dp.toPx())
        }) {
            Box(Modifier.size(48.dp, 40.dp).clickable(canLess, role = Role.Button, onClick = onLess).alpha(if (canLess) 1f else .3f), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Remove, minus, Modifier.size(20.dp)) }
            Box(Modifier.size(48.dp, 40.dp).clickable(canMore, role = Role.Button, onClick = onMore).alpha(if (canMore) 1f else .3f), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Add, plus, Modifier.size(20.dp)) }
        }
    }
}

/** Une ligne du menu « ••• ». */
class MenuItem(val label: String, val icon: ImageVector, val danger: Boolean = false, val onClick: () -> Unit)

/** Bouton « ••• » et son menu. */
@Composable
fun MoreMenu(items: List<MenuItem>, label: String = "Actions", tint: Color = LocalContentColor.current) {
    var open by remember { mutableStateOf(false) }
    val c = MaterialTheme.colorScheme
    if (items.isEmpty()) return
    Box {
        IconButton(onClick = { open = true }) { Icon(Icons.Rounded.MoreHoriz, label, tint = tint) }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(22.dp), containerColor = c.surfaceContainerLowest, shadowElevation = 14.dp, tonalElevation = 0.dp) {
            items.forEach { i ->
                val col = if (i.danger) c.error else c.onSurface
                DropdownMenuItem(text = { Text(i.label, fontSize = 16.sp, lineHeight = 22.sp, color = col, textAlign = androidx.compose.ui.text.style.TextAlign.Start, modifier = Modifier.widthIn(min = 170.dp)) }, onClick = { open = false; i.onClick() },
                    trailingIcon = { Icon(i.icon, null, Modifier.size(21.dp), tint = col) }, contentPadding = PaddingValues(horizontal = 18.dp))
            }
        }
    }
}

// ---------------------------------------------------------------------- fenêtres

/** Fond et cellules d'une fenêtre : en sombre, un cran plus clair que l'écran derrière. */
@Composable
private fun SheetColors(content: @Composable () -> Unit) {
    val c = MaterialTheme.colorScheme
    val dark = c.background.red < .5f
    MaterialTheme(colorScheme = if (dark) c.copy(background = Color(0xFF1C1C1E), surface = Color(0xFF1C1C1E), surfaceContainerLowest = Color(0xFF2C2C2E), surfaceContainerLow = Color(0xFF323235),
        surfaceContainer = Color(0xFF38383B), surfaceContainerHigh = Color(0xFF3A3A3D)) else c, typography = MaterialTheme.typography, content = content)
}

/**
 * Fenêtre : une feuille qui monte du bas, titre et croix en haut, bouton principal en bas sur toute la largeur.
 * Pour confirmer une seule chose, voir [Alert].
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AlertDialog(onDismissRequest: () -> Unit, confirmButton: @Composable () -> Unit = {}, title: @Composable () -> Unit = {}, text: (@Composable () -> Unit)? = null, dismissButton: (@Composable () -> Unit)? = null) = SheetColors {
    val c = MaterialTheme.colorScheme
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onDismissRequest = onDismissRequest, sheetState = state, containerColor = c.background, contentColor = c.onBackground, tonalElevation = 0.dp, shape = RoundedCornerShape(topStart = 34.dp, topEnd = 34.dp),
        scrimColor = Color.Black.copy(alpha = .38f), dragHandle = { Box(Modifier.padding(top = 7.dp, bottom = 4.dp).size(38.dp, 5.dp).background(c.surfaceContainerHighest, CircleShape)) }) {
        CompositionLocalProvider(LocalInCard provides false, LocalInBar provides false, LocalActions provides Actions.NONE, LocalTextStyle provides MaterialTheme.typography.bodyLarge) {
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 16.dp, top = 8.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f).semantics { heading() }) {
                    CompositionLocalProvider(LocalTextStyle provides LocalTextStyle.current.copy(fontSize = 22.sp, lineHeight = 27.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.02).em)) { title() }
                }
                Spacer(Modifier.width(12.dp))
                Box(Modifier.size(40.dp).clip(CircleShape).background(c.surfaceContainerHigh).clickable(role = Role.Button) { scope.launch { state.hide(); onDismissRequest() } }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Rounded.Close, "Fermer", Modifier.size(20.dp), tint = c.onSurfaceVariant)
                }
            }
            if (text != null) Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
                // Hauteur bornée : un contenu qui défile déjà de lui-même reste permis ici
                Box(Modifier.fillMaxWidth().heightIn(max = 3000.dp)) { text() }
            }
            Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 14.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                CompositionLocalProvider(LocalActions provides Actions.SHEET) { confirmButton() }
                dismissButton?.invoke()
            }
        }
    }
}

/** Petite question au milieu de l'écran. [danger] : l'action efface quelque chose. */
@Composable
fun Alert(onDismissRequest: () -> Unit, confirmButton: @Composable () -> Unit, title: @Composable () -> Unit, text: (@Composable () -> Unit)? = null, dismissButton: (@Composable () -> Unit)? = null, danger: Boolean = false) = SheetColors {
    val c = MaterialTheme.colorScheme
    Dialog(onDismissRequest) {
        Column(Modifier.widthIn(max = 320.dp).fillMaxWidth().clip(RoundedCornerShape(34.dp)).background(if (c.background.red < .5f) c.surfaceContainerLowest else Color.White).padding(start = 16.dp, end = 16.dp, top = 24.dp, bottom = 16.dp)) {
            CompositionLocalProvider(LocalContentColor provides c.onSurface, LocalInCard provides true, LocalInBar provides false) {
                Box(Modifier.padding(horizontal = 8.dp).semantics { heading() }) { CompositionLocalProvider(LocalTextStyle provides MaterialTheme.typography.bodyLarge.copy(fontSize = 18.sp, fontWeight = FontWeight.Bold)) { title() } }
                if (text != null) Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 8.dp).padding(top = 8.dp)) {
                    CompositionLocalProvider(LocalContentColor provides c.onSurfaceVariant, LocalTextStyle provides MaterialTheme.typography.bodyMedium) { Box(Modifier.fillMaxWidth().heightIn(max = 3000.dp)) { text() } }
                }
                Row(Modifier.fillMaxWidth().padding(top = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (dismissButton != null) CompositionLocalProvider(LocalActions provides Actions.ALERT_CANCEL) { Box(Modifier.weight(1f)) { dismissButton() } }
                    CompositionLocalProvider(LocalActions provides if (danger) Actions.ALERT_DANGER else Actions.ALERT) { Box(Modifier.weight(1f)) { confirmButton() } }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------- listes groupées

/** Lignes l'une sous l'autre, séparées par un trait fin en retrait. */
@Composable
fun Grouped(modifier: Modifier = Modifier, inset: Dp = 16.dp, content: @Composable () -> Unit) {
    val line = MaterialTheme.colorScheme.outlineVariant
    val ys = remember { ArrayList<Int>() }
    Layout(content, modifier.fillMaxWidth().drawWithContent {
        drawContent()
        for (y in ys) drawLine(line, Offset(inset.toPx(), y.toFloat()), Offset(size.width, y.toFloat()), 1f)
    }) { m, cons ->
        val p = m.map { it.measure(cons.copy(minHeight = 0, maxHeight = Constraints.Infinity)) }
        ys.clear(); var y = 0
        p.forEach { if (it.height > 0) { if (y > 0) ys += y; y += it.height } }
        layout(cons.maxWidth, y) { var t = 0; p.forEach { it.place(0, t); t += it.height } }
    }
}

/** Ligne d'une longue liste (LazyColumn) qui dessine sa part de la carte : coins arrondis en haut de la première, en bas de la dernière. */
@Composable
fun GroupRow(first: Boolean, last: Boolean, inset: Dp = 16.dp, side: Dp = 16.dp, onClick: (() -> Unit)? = null, padding: PaddingValues = PaddingValues(horizontal = 16.dp, vertical = 10.dp), content: @Composable RowScope.() -> Unit) {
    val c = MaterialTheme.colorScheme
    val r = 22.dp
    val shape = RoundedCornerShape(if (first) r else 0.dp, if (first) r else 0.dp, if (last) r else 0.dp, if (last) r else 0.dp)
    Row(Modifier.fillMaxWidth().padding(horizontal = side).clip(shape).background(c.surfaceContainerLowest)
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
        .drawBehind { if (!first) drawLine(c.outlineVariant, Offset(inset.toPx(), 0f), Offset(size.width, 0f), 1f) }
        .heightIn(min = 52.dp).padding(padding), verticalAlignment = Alignment.CenterVertically, content = content)
}

/** Choix unique : une carte de lignes, la coche à droite de celle qui est choisie. */
@Composable
fun <T> Choices(options: List<Pair<T, String>>, selected: T, modifier: Modifier = Modifier, detail: (T) -> String? = { null }, onSelect: (T) -> Unit) {
    val c = MaterialTheme.colorScheme
    Grouped(modifier.clip(RoundedCornerShape(22.dp)).background(c.surfaceContainerLowest)) {
        options.forEach { (v, l) ->
            Row(Modifier.fillMaxWidth().selectable(v == selected, role = Role.RadioButton) { onSelect(v) }.heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(l)
                    detail(v)?.let { Text(it, fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant) }
                }
                if (v == selected) Icon(Icons.Rounded.Check, null, Modifier.size(22.dp), tint = c.primary) else Spacer(Modifier.width(22.dp))
            }
        }
    }
}

/** Ligne blanche arrondie d'une fenêtre : un nom à gauche, un réglage à droite. */
@Composable
fun Cell(label: String, modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    Row(modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(MaterialTheme.colorScheme.surfaceContainerLowest).heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f)); content()
    }
}

@Composable
fun HorizontalDivider(modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.outlineVariant) = Box(modifier.fillMaxWidth().height(.5.dp).background(color))

// ---------------------------------------------------------------------- choix et champs

@Composable
fun Switch(checked: Boolean, onCheckedChange: ((Boolean) -> Unit)?, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val c = MaterialTheme.colorScheme
    val x by animateFloatAsState(if (checked) 1f else 0f, tween(260, easing = SoftCurve), label = "interrupteur")
    val bg by animateColorAsState(if (checked) Color(0xFF34C759) else c.surfaceContainerHighest, tween(220), label = "fond")
    Box(modifier.then(if (onCheckedChange != null) Modifier.toggleable(checked, remember { MutableInteractionSource() }, null, enabled, Role.Switch, onCheckedChange) else Modifier).minimumInteractiveComponentSize().alpha(if (enabled) 1f else .4f)
        .size(64.dp, 28.dp).drawBehind {
            val r = CornerRadius(size.height / 2)
            drawRoundRect(bg, cornerRadius = r)
            val p = 2.dp.toPx(); val w = 38.dp.toPx()
            drawRoundRect(Color.White, Offset(p + (size.width - w - 2 * p) * x, p), Size(w, size.height - 2 * p), CornerRadius(size.height / 2 - p))
        })
}

/** Case ronde des listes. */
@Composable
fun Checkbox(checked: Boolean, onCheckedChange: ((Boolean) -> Unit)?, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val c = MaterialTheme.colorScheme
    val s by animateFloatAsState(if (checked) 1f else 0f, spring(.6f, 700f), label = "coche")
    Box(modifier.then(if (onCheckedChange != null) Modifier.size(44.dp).clip(CircleShape).toggleable(checked, enabled = enabled, role = Role.Checkbox, onValueChange = onCheckedChange) else Modifier), contentAlignment = Alignment.Center) {
        Box(Modifier.size(25.dp).then(if (checked) Modifier.background(c.primary, CircleShape) else Modifier.border(1.7.dp, c.outline, CircleShape)), contentAlignment = Alignment.Center) {
            if (s > 0f) Icon(Icons.Rounded.Check, null, Modifier.size(17.dp).scale(s), tint = c.onPrimary)
        }
    }
}

@Composable
private fun Chip(onClick: () -> Unit, bg: Color, fg: Color, modifier: Modifier, on: Boolean?, label: @Composable () -> Unit, leading: (@Composable () -> Unit)?, trailing: (@Composable () -> Unit)?) {
    val src = remember { MutableInteractionSource() }
    Row(modifier.padding(vertical = 4.dp).press(src).clip(RoundedCornerShape(50)).background(bg)
        .then(if (on != null) Modifier.selectable(on, src, androidx.compose.foundation.LocalIndication.current, role = Role.Checkbox, onClick = onClick) else Modifier.clickable(src, androidx.compose.foundation.LocalIndication.current, role = Role.Button, onClick = onClick))
        .heightIn(min = 38.dp).padding(horizontal = 14.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        CompositionLocalProvider(LocalContentColor provides fg, LocalTextStyle provides LocalTextStyle.current.copy(fontSize = 15.sp, lineHeight = 19.sp, fontWeight = FontWeight.Medium)) {
            leading?.let { Box(Modifier.sizeIn(maxWidth = 18.dp, maxHeight = 18.dp)) { it() } }; label(); trailing?.let { Box(Modifier.sizeIn(maxWidth = 18.dp, maxHeight = 18.dp)) { it() } }
        }
    }
}

@Composable
private fun chipBack() = MaterialTheme.colorScheme.let { if (LocalInCard.current) it.surfaceContainerHigh else it.surfaceContainerLowest }

@Composable
fun FilterChip(selected: Boolean, onClick: () -> Unit, label: @Composable () -> Unit, modifier: Modifier = Modifier, leadingIcon: (@Composable () -> Unit)? = null, trailingIcon: (@Composable () -> Unit)? = null) {
    val c = MaterialTheme.colorScheme
    Chip(onClick, if (selected) c.primary else chipBack(), if (selected) c.onPrimary else c.onSurface, modifier, selected, label, leadingIcon, trailingIcon)
}

/** Forme donnée aux champs de recherche : capsule grise. */
val SearchShape: Shape = RoundedCornerShape(28.dp)

/** Champ : nom au-dessus, fond blanc arrondi (gris dans une carte). Avec [SearchShape] : champ de recherche. */
@Composable
fun OutlinedTextField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, label: (@Composable () -> Unit)? = null, placeholder: (@Composable () -> Unit)? = null,
    leadingIcon: (@Composable () -> Unit)? = null, trailingIcon: (@Composable () -> Unit)? = null, suffix: (@Composable () -> Unit)? = null, supportingText: (@Composable () -> Unit)? = null, isError: Boolean = false,
    visualTransformation: VisualTransformation = VisualTransformation.None, keyboardOptions: KeyboardOptions = KeyboardOptions.Default, keyboardActions: KeyboardActions = KeyboardActions.Default,
    singleLine: Boolean = false, minLines: Int = 1, maxLines: Int = if (singleLine) 1 else Int.MAX_VALUE, shape: Shape = RoundedCornerShape(14.dp)) {
    val c = MaterialTheme.colorScheme
    val src = remember { MutableInteractionSource() }
    val focused by src.collectIsFocusedAsState()
    val gray = shape == SearchShape || LocalInCard.current
    val style = MaterialTheme.typography.bodyLarge.copy(color = c.onSurface)
    BasicTextField(value, onValueChange, modifier, enabled, textStyle = style, cursorBrush = SolidColor(c.primary), visualTransformation = visualTransformation,
        keyboardOptions = keyboardOptions, keyboardActions = keyboardActions, singleLine = singleLine, minLines = minLines, maxLines = maxLines, interactionSource = src) { inner ->
        Column {
            val small = LocalTextStyle.current.copy(fontSize = 13.sp, lineHeight = 17.sp)
            if (label != null) CompositionLocalProvider(LocalContentColor provides c.onSurfaceVariant, LocalTextStyle provides small) { Box(Modifier.padding(start = 16.dp, top = 8.dp, bottom = 6.dp)) { label() } }
            Row(Modifier.fillMaxWidth().clip(shape).background(if (gray) c.surfaceContainerHigh else c.surfaceContainerLowest)
                .then(if (isError || focused) Modifier.border(2.dp, if (isError) c.error else c.primary, shape) else Modifier)
                .heightIn(min = 48.dp).padding(start = if (leadingIcon != null) 14.dp else 16.dp, end = if (trailingIcon != null) 2.dp else 16.dp),
                verticalAlignment = if (singleLine) Alignment.CenterVertically else Alignment.Top) {
                CompositionLocalProvider(LocalContentColor provides c.onSurfaceVariant) {
                    if (leadingIcon != null) { Box(Modifier.size(20.dp), propagateMinConstraints = true) { leadingIcon() }; Spacer(Modifier.width(9.dp)) }
                    Box(Modifier.weight(1f).padding(vertical = 12.dp)) {
                        if (value.isEmpty() && placeholder != null) CompositionLocalProvider(LocalTextStyle provides style.copy(color = c.onSurfaceVariant)) { placeholder() }
                        inner()
                    }
                    suffix?.invoke(); trailingIcon?.invoke()
                }
            }
            if (supportingText != null) CompositionLocalProvider(LocalContentColor provides if (isError) c.error else c.onSurfaceVariant, LocalTextStyle provides small) { Box(Modifier.padding(start = 16.dp, end = 16.dp, top = 5.dp)) { supportingText() } }
        }
    }
}

/** Coche d'une ligne à choix unique. */
@Composable
fun RadioButton(selected: Boolean, onClick: (() -> Unit)?, modifier: Modifier = Modifier) =
    Checkbox(selected, if (onClick != null) ({ onClick() }) else null, modifier)

/** Liste d'un onglet ou d'un écran : grand titre en tête, qui devient une petite barre quand on descend. */
@Composable
fun TitledList(title: String, modifier: Modifier = Modifier, state: androidx.compose.foundation.lazy.LazyListState = androidx.compose.foundation.lazy.rememberLazyListState(), again: Int = 0,
    spacing: Dp = 0.dp, content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
    val far by remember(state) { androidx.compose.runtime.derivedStateOf { state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > 130 } }
    val first = remember { again }
    androidx.compose.runtime.LaunchedEffect(again) { if (again != first) state.animateScrollToItem(0) }
    Box(modifier.fillMaxSize()) {
        androidx.compose.foundation.lazy.LazyColumn(Modifier.fillMaxSize(), state, contentPadding = PaddingValues(bottom = LocalBottomPad.current), verticalArrangement = Arrangement.spacedBy(spacing), content = content)
        MiniBar(title, far)
    }
}
