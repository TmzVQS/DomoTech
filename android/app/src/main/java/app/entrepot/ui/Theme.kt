package app.entrepot.ui

import androidx.compose.ui.platform.LocalContext
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import android.net.Uri
import android.content.Intent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.em
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/*
 * Les couleurs et les petites briques visuelles de DomoTech : fond gris clair (noir en sombre), cartes blanches sans
 * contour, pastilles pleines, listes groupées, un seul bleu d'accent. Les barres, fenêtres, boutons et champs sont dans
 * Bricks.kt, la barre d'onglets dans Shell.kt.
 */

val LightColors: ColorScheme = lightColorScheme(
    primary = Color(0xFF1F5FC8), onPrimary = Color.White,
    primaryContainer = Color(0xFFDCE8FC), onPrimaryContainer = Color(0xFF16407F),
    secondary = Color(0xFF1F5FC8), onSecondary = Color.White,
    secondaryContainer = Color(0xFFDCE8FC), onSecondaryContainer = Color(0xFF16407F),
    background = Color(0xFFF2F2F7), onBackground = Color.Black,
    surface = Color(0xFFF2F2F7), onSurface = Color.Black,
    surfaceVariant = Color(0xFFE5E5EA), onSurfaceVariant = Color(0xFF64646B),
    surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFF7F7FA),
    surfaceContainer = Color(0xFFECECF1), surfaceContainerHigh = Color(0xFFEAEAEF),
    surfaceContainerHighest = Color(0xFFDDDDE3), surfaceTint = Color.Transparent,
    outline = Color(0xFF8A8A90), outlineVariant = Color(0x2B3C3C43),
    error = Color(0xFFC6001A), onError = Color.White, errorContainer = Color(0xFFFFE1E0), onErrorContainer = Color(0xFF7A0010),
    inverseSurface = Color(0xFF2C2C2E), inverseOnSurface = Color.White,
)

val DarkColors: ColorScheme = darkColorScheme(
    primary = Color(0xFF6FA5FF), onPrimary = Color(0xFF06204A),
    primaryContainer = Color(0xFF17305A), onPrimaryContainer = Color(0xFFD5E3FC),
    secondary = Color(0xFF6FA5FF), onSecondary = Color(0xFF06204A),
    secondaryContainer = Color(0xFF17305A), onSecondaryContainer = Color(0xFFD5E3FC),
    background = Color.Black, onBackground = Color.White,
    surface = Color.Black, onSurface = Color.White,
    surfaceVariant = Color(0xFF3A3A3C), onSurfaceVariant = Color(0xFFAEAEB6),
    surfaceContainerLowest = Color(0xFF1C1C1E), surfaceContainerLow = Color(0xFF232326),
    surfaceContainer = Color(0xFF2A2A2D), surfaceContainerHigh = Color(0xFF2C2C2E),
    surfaceContainerHighest = Color(0xFF3F3F43), surfaceTint = Color.Transparent,
    outline = Color(0xFF7C7C82), outlineVariant = Color(0x5C787880),
    error = Color(0xFFFF7A73), onError = Color(0xFF3A0604), errorContainer = Color(0xFF4A1513), onErrorContainer = Color(0xFFFFDAD7),
    inverseSurface = Color(0xFF3A3A3C), inverseOnSurface = Color.White,
)

/** Couleurs sombres en ce moment ? (réglage Apparence compris, contrairement à isSystemInDarkTheme) */
@Composable fun isDark() = MaterialTheme.colorScheme.onSurface == Color.White

/** Couleurs fixes des pastilles et des états (les mêmes partout). */
object Tone {
    @Composable fun blue() = MaterialTheme.colorScheme.primary
    @Composable fun green() = if (isDark()) Color(0xFF30D158) else Color(0xFF1F7F3B)
    @Composable fun orange() = if (isDark()) Color(0xFFFF9F45) else Color(0xFFC25700)
    @Composable fun berry() = if (isDark()) Color(0xFFFF6B8B) else Color(0xFFC9184A)
    @Composable fun violet() = if (isDark()) Color(0xFFA78BFA) else Color(0xFF6B4FD8)
    @Composable fun teal() = if (isDark()) Color(0xFF5AD1CE) else Color(0xFF0B7573)
    @Composable fun red() = if (isDark()) Color(0xFFFF7A73) else Color(0xFFD0342C)
    @Composable fun gray() = if (isDark()) Color(0xFFAEAEB6) else Color(0xFF6E6E76)
    @Composable fun good() = if (isDark()) Color(0xFF4CC27D) else Color(0xFF1B7A45)
    @Composable fun warn() = if (isDark()) Color(0xFFE8B33C) else Color(0xFF8A5A00)
}

/** Couleur de chaque appli suivie. */
@Composable
fun app.entrepot.data.Source.tint(): Color = when (this) {
    app.entrepot.data.Source.NUTRIFOOD -> Tone.green(); app.entrepot.data.Source.MELODYX -> Tone.violet()
    app.entrepot.data.Source.MONIVIE -> Tone.berry(); app.entrepot.data.Source.MONISPORT -> Tone.orange()
    app.entrepot.data.Source.MEDIFICHE -> Tone.teal(); app.entrepot.data.Source.CALENDRIMOI -> Tone.red()
}

/** Place à laisser en bas des onglets pour la barre flottante. */
val LocalBottomPad = androidx.compose.runtime.compositionLocalOf { 0.dp }

/** Grand titre d'un onglet, avec ses boutons ronds à droite. [eyebrow] : petite ligne au-dessus ; [side] : marge déjà prise. */
@Composable
fun ScreenTitle(text: String, eyebrow: String? = null, side: Dp = 0.dp, actions: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp - side, top = 12.dp, end = 16.dp - side, bottom = 10.dp), verticalAlignment = Alignment.Bottom) {
        Column(Modifier.weight(1f)) {
            if (eyebrow != null) Text(eyebrow.uppercase(java.util.Locale.FRENCH), fontSize = 13.sp, lineHeight = 17.sp, fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(text, fontSize = 34.sp, lineHeight = 40.sp, letterSpacing = (-0.025).em, fontWeight = FontWeight.Bold, modifier = Modifier.semantics { heading() })
        }
        CompositionLocalProvider(LocalInBar provides true) { Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { actions() } }
    }
}

/** Titre de section. */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) =
    Text(text, fontSize = 21.sp, lineHeight = 26.sp, letterSpacing = (-0.02).em, fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.onSurface,
        modifier = modifier.padding(start = 4.dp, end = 4.dp, top = 22.dp, bottom = 10.dp).semantics { heading() })

/** Petit titre gris au-dessus d'un groupe de réglages. */
@Composable
fun GroupLabel(text: String, modifier: Modifier = Modifier) =
    Text(text.uppercase(java.util.Locale.FRENCH), fontSize = 13.sp, lineHeight = 17.sp, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 8.dp).semantics { heading() })

/** Petite explication grise sous un groupe. */
@Composable
fun Footnote(text: String, modifier: Modifier = Modifier) =
    Text(text, fontSize = 13.sp, lineHeight = 17.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp))

/** Carte arrondie, sans contour ; cliquable si [onClick]. */
@Composable
fun Card(modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.surfaceContainerLowest, onClick: (() -> Unit)? = null,
    padding: Dp = 16.dp, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(color)
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(padding)) {
        CompositionLocalProvider(LocalInCard provides true) { content() }
    }
}

/** Carte dont chaque ligne est séparée par un trait fin (menus, réglages). */
@Composable
fun MenuCard(modifier: Modifier = Modifier, inset: Dp = 64.dp, content: @Composable () -> Unit) =
    Grouped(modifier.clip(RoundedCornerShape(22.dp)).background(MaterialTheme.colorScheme.surfaceContainerLowest), inset) {
        CompositionLocalProvider(LocalInCard provides true) { content() }
    }

/** Pastille : icône blanche sur un carré arrondi de couleur. */
@Composable
fun IconBadge(icon: ImageVector, tint: Color, size: Dp = 34.dp) {
    // En sombre, les teintes sont claires : on les fonce pour que le dessin blanc reste lisible
    val base = if (isDark()) androidx.compose.ui.graphics.lerp(tint, Color.Black, .3f) else tint
    val top = androidx.compose.ui.graphics.lerp(base, Color.White, .16f)
    Box(Modifier.size(size).clip(RoundedCornerShape(26)).background(Brush.verticalGradient(listOf(top, base))), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = Color.White, modifier = Modifier.size(size * 0.6f))
    }
}

/** Chevron gris des lignes qui ouvrent un écran. */
@Composable
fun Chevron() = Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.outline)

/** Ligne de menu : pastille, titre, sous-titre, valeur grise, flèche. */
@Composable
fun MenuRow(icon: ImageVector, tint: Color, title: String, subtitle: String? = null, value: String? = null, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick).heightIn(min = 54.dp).padding(start = 16.dp, end = 12.dp, top = 9.dp, bottom = 9.dp),
        verticalAlignment = Alignment.CenterVertically) {
        IconBadge(icon, tint)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title)
            if (subtitle != null) Text(subtitle, fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        if (value != null) Text(value, color = c.onSurfaceVariant, maxLines = 1, modifier = Modifier.padding(start = 8.dp))
        Spacer(Modifier.width(4.dp)); Chevron()
    }
}

/** Réglage : nom, explication, interrupteur ; toute la ligne se touche. */
@Composable
fun SwitchRow(title: String, detail: String?, on: Boolean, enabled: Boolean = true, extra: String? = null, onChange: (Boolean) -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().toggleable(on, enabled = enabled, role = androidx.compose.ui.semantics.Role.Switch, onValueChange = onChange).heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title)
            if (detail != null) Text(detail, fontSize = 13.sp, lineHeight = 17.sp, color = c.onSurfaceVariant)
            if (extra != null) Text(extra, fontSize = 13.sp, lineHeight = 17.sp, color = c.primary)
        }
        Spacer(Modifier.width(12.dp)); Switch(on, null, enabled = enabled)
    }
}

/** Barre de progression arrondie et colorée. */
@Composable
fun ColorBar(progress: Float, color: Color, modifier: Modifier = Modifier, height: Dp = 8.dp) {
    Box(modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(height)).background(color.copy(alpha = 0.18f))) {
        Box(Modifier.fillMaxWidth(progress.coerceIn(0f, 1f)).height(height).clip(RoundedCornerShape(height)).background(color))
    }
}

/** Bouton qui arrête ou efface quelque chose, en rouge. */
@Composable
fun DangerButton(text: String, icon: ImageVector, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val e = MaterialTheme.colorScheme.error
    val shape = RoundedCornerShape(50)
    Row(modifier.clip(shape).background(e.copy(alpha = .11f)).clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 18.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.size(19.dp), tint = e); Spacer(Modifier.width(8.dp)); Text(text, color = e, fontWeight = FontWeight.SemiBold)
    }
}

/** Petite étiquette colorée (« Envoyée », « En attente »…). */
@Composable
fun Tag(text: String, color: Color) {
    Text(text, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, color = color,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(color.copy(alpha = 0.14f)).padding(horizontal = 10.dp, vertical = 4.dp))
}

/**
 * Sélecteur à plusieurs choix (Photos ou Vidéos, périodes…) : capsule grise, pastille blanche qui
 * glisse, et un texte qui rapetisse plutôt que de passer à la ligne (gros texte, écran étroit, pliant fermé).
 */
@Composable
fun <T> Segmented(options: List<Pair<T, String>>, selected: T, modifier: Modifier = Modifier, onSelect: (T) -> Unit) {
    val c = MaterialTheme.colorScheme
    val dark = isDark()
    val at by androidx.compose.animation.core.animateFloatAsState(options.indexOfFirst { it.first == selected }.coerceAtLeast(0).toFloat(),
        androidx.compose.animation.core.tween(280, easing = SoftCurve), label = "choix")
    Row(modifier.fillMaxWidth().height(androidx.compose.foundation.layout.IntrinsicSize.Min).clip(RoundedCornerShape(50))
        .background(if (dark) c.surfaceContainerHigh else c.surfaceVariant).padding(3.dp).drawBehind {
            // Rien de choisi encore : aucune case ne doit paraître cochée
            if (options.none { it.first == selected }) return@drawBehind
            val w = size.width / options.size
            val r = androidx.compose.ui.geometry.CornerRadius(size.height / 2)
            if (!dark) drawRoundRect(Color.Black.copy(alpha = .07f), Offset(w * at, 1.5.dp.toPx()), Size(w, size.height), r)
            drawRoundRect(if (dark) Color(0xFF636366) else Color.White, Offset(w * at, 0f), Size(w, size.height), r)
        }) {
        options.forEach { (value, label) ->
            val on = value == selected
            Box(Modifier.weight(1f).fillMaxHeight().heightIn(min = 36.dp).clip(RoundedCornerShape(50))
                .selectable(on, role = androidx.compose.ui.semantics.Role.Tab) { onSelect(value) }.padding(horizontal = 8.dp, vertical = 8.dp), contentAlignment = Alignment.Center) {
                androidx.compose.foundation.text.BasicText(label, maxLines = 1, softWrap = false,
                    style = androidx.compose.ui.text.TextStyle(color = c.onSurface, fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium, fontSize = 15.sp, lineHeight = 21.sp,
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center),
                    autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = 9.sp, maxFontSize = 15.sp, stepSize = 0.5.sp))
            }
        }
    }
}

/** Texte sur une seule ligne : rapetisse au lieu de passer à la ligne (gros texte, écran étroit). */
@Composable
fun OneLine(text: String, style: androidx.compose.ui.text.TextStyle = androidx.compose.ui.text.TextStyle.Default, max: androidx.compose.ui.unit.TextUnit = 17.sp) {
    val base = androidx.compose.material3.LocalTextStyle.current.merge(style)
    val color = if (style.color != Color.Unspecified) style.color else androidx.compose.material3.LocalContentColor.current
    androidx.compose.foundation.text.BasicText(text, maxLines = 1, softWrap = false, style = base.copy(color = color, lineHeight = androidx.compose.ui.unit.TextUnit.Unspecified),
        autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = 7.sp, maxFontSize = max, stepSize = 0.5.sp))
}

/** Espace vertical régulier entre cartes. */
val CardGap = Arrangement.spacedBy(12.dp)

/** Petit texte gris d'explication. */
@Composable
fun Small(text: String, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurfaceVariant) =
    Text(text, fontSize = 13.sp, lineHeight = 17.sp, color = color, modifier = modifier)

/** Page d'un onglet : grand titre, qui devient une petite barre quand on descend. */
@Composable
fun TitledScroll(title: String, scroll: androidx.compose.foundation.ScrollState = androidx.compose.foundation.rememberScrollState(), actions: @Composable RowScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    val far by androidx.compose.runtime.remember(scroll) { androidx.compose.runtime.derivedStateOf { scroll.value > 130 } }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(bottom = LocalBottomPad.current)) {
            ScreenTitle(title, actions = actions)
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp), content = content)
        }
        MiniBar(title, far)
    }
}

/** Barre d'un écran ouvert par-dessus un onglet : retour, titre, actions. */
@Composable
fun Bar(title: String, onBack: () -> Unit, actions: @Composable RowScope.() -> Unit = {}) =
    TopAppBar({ Text(title, maxLines = 2, overflow = TextOverflow.Ellipsis) }, navigationIcon = { IconButton(onBack) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Retour") } }, actions = actions)

/** Écran ouvert par-dessus un onglet. */
@Composable
fun SubScreen(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Bar(title, onBack)
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(horizontal = 16.dp).padding(top = 6.dp, bottom = LocalBottomPad.current), content = content)
    }
}

/** Ligne libre d'une carte groupée : mêmes marges et même hauteur que les autres. */
@Composable
fun CardRow(modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) =
    Row(modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically, content = content)
