package app.entrepot.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Mêmes couleurs que l'appli de l'ordinateur : sobres, un seul bleu d'accent. */
object Palette {
    val good = Color(0xFF238F55)
    val goodDark = Color(0xFF4CC27D)
    val warn = Color(0xFFB7800F)
    val warnDark = Color(0xFFE8B33C)
}

val LightColors = lightColorScheme(
    primary = Color(0xFF2F6FD6), onPrimary = Color.White,
    primaryContainer = Color(0xFFE2ECFB), onPrimaryContainer = Color(0xFF16407F),
    background = Color(0xFFF6F7F9), onBackground = Color(0xFF1D2228),
    surface = Color(0xFFF6F7F9), onSurface = Color(0xFF1D2228),
    surfaceContainerLowest = Color.White, surfaceContainerLow = Color.White, surfaceContainer = Color.White,
    surfaceContainerHigh = Color.White, surfaceContainerHighest = Color(0xFFEDEFF3),
    onSurfaceVariant = Color(0xFF666F7B), outline = Color(0xFFC9CED6), outlineVariant = Color(0xFFE3E6EB),
    error = Color(0xFFC93C3C), secondaryContainer = Color(0xFFE2ECFB), onSecondaryContainer = Color(0xFF16407F),
)

val DarkColors = darkColorScheme(
    primary = Color(0xFF6A9BF4), onPrimary = Color(0xFF0C2347),
    primaryContainer = Color(0xFF1E355C), onPrimaryContainer = Color(0xFFD5E3FC),
    background = Color(0xFF15171B), onBackground = Color(0xFFE8EAED),
    surface = Color(0xFF15171B), onSurface = Color(0xFFE8EAED),
    surfaceContainerLowest = Color(0xFF1F2228), surfaceContainerLow = Color(0xFF1F2228), surfaceContainer = Color(0xFF1F2228),
    surfaceContainerHigh = Color(0xFF1F2228), surfaceContainerHighest = Color(0xFF2A2E35),
    onSurfaceVariant = Color(0xFF9AA0A8), outline = Color(0xFF4A505A), outlineVariant = Color(0xFF2D3139),
    error = Color(0xFFEF6B6B), secondaryContainer = Color(0xFF1E355C), onSecondaryContainer = Color(0xFFD5E3FC),
)

/** Une carte : fond, bord fin, coins arrondis. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val c = MaterialTheme.colorScheme
    Column(
        modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(c.surfaceContainer)
            .border(1.dp, c.outlineVariant, RoundedCornerShape(18.dp)).padding(18.dp),
        content = content,
    )
}

/** Pastille ronde avec une icône. */
@Composable
fun IconBadge(icon: ImageVector, tint: Color, size: Int = 44) {
    Box(Modifier.size(size.dp).clip(CircleShape).background(tint.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = tint, modifier = Modifier.size((size * 0.52).dp))
    }
}

/** Petite étiquette d'état (« Envoyée », « En attente »). */
@Composable
fun Chip(text: String, color: Color) {
    Row(Modifier.clip(RoundedCornerShape(50)).background(color.copy(alpha = 0.13f)).padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(7.dp).clip(CircleShape).background(color))
        Text("  $text", fontSize = 12.5.sp, color = color, fontWeight = FontWeight.Medium)
    }
}

@Composable
fun SectionTitle(text: String) = Text(text.uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.6.sp,
    color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp, top = 22.dp, bottom = 8.dp))
