package app.entrepot.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.entrepot.data.Chart
import app.entrepot.data.ChartKind
import app.entrepot.data.Section
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sqrt

/**
 * Couleurs des séries : palette validée pour les daltonismes, dans un ordre fixe
 * (les mêmes que l'appli de l'ordinateur, bureau/src/look.rs).
 */
object Series {
    private val light = listOf(0xFF257DE0, 0xFFF47230, 0xFF00B894, 0xFFF2A600, 0xFFEE7FAC, 0xFF008A17, 0xFF6A4CE2, 0xFFEC4647).map { Color(it) }
    private val dark = listOf(0xFF338CED, 0xFFE76624, 0xFF00A888, 0xFFD28E05, 0xFFE24D8B, 0xFF0AAC23, 0xFF9887EF, 0xFFEB6263).map { Color(it) }
    private val otherLight = Color(0xFFB4BAC3)
    private val otherDark = Color(0xFF5B616B)

    @Composable
    private fun isDark(): Boolean = MaterialTheme.colorScheme.background.let { 0.2126f * it.red + 0.7152f * it.green + 0.0722f * it.blue } < 0.5f

    @Composable
    fun color(i: Int): Color = (if (isDark()) dark else light)[((i % 8) + 8) % 8]

    @Composable
    fun other(): Color = if (isDark()) otherDark else otherLight
}

/** Nombre lisible à la française : « 1 720 », « 4,4 ». */
fun num(v: Double, decimals: Int): String {
    val s = "%,.${decimals}f".format(java.util.Locale.FRANCE, v)
    return s.replace(' ', ' ')
}

/** Pas de graduation « rond » (1, 2, 2,5, 5 × 10ⁿ). */
private fun niceStep(raw: Double): Double {
    if (raw <= 0 || raw.isNaN() || raw.isInfinite()) return 1.0
    val mag = 10.0.pow(floor(log10(raw)))
    val f = raw / mag
    return mag * when { f <= 1 -> 1.0; f <= 2 -> 2.0; f <= 2.5 -> 2.5; f <= 5 -> 5.0; else -> 10.0 }
}

private fun Chart.format(v: Double): String = when (unit) {
    "" -> num(v, decimals)
    "s" -> num(v / 60, 0) + " min"
    else -> num(v, decimals) + " " + unit
}

/** Une part de camembert. */
data class Slice(val label: String, val value: Double, val tooltip: String, val color: Color)

/** Au plus 7 parts en couleur ; le reste est regroupé dans « Autres » (gris). */
@Composable
fun slices(items: List<Triple<String, Double, String>>, other: Double, fmt: (Double) -> String): List<Slice> {
    val total = items.sumOf { it.second } + other.coerceAtLeast(0.0)
    val out = mutableListOf<Slice>()
    var rest = other.coerceAtLeast(0.0)
    var k = 0
    for ((label, value, tooltip) in items) {
        if (value <= 0) continue
        if (label == "Autres" || k >= 7) { rest += value; continue }
        out += Slice(label, value, tooltip, Series.color(k))
        k++
    }
    if (rest > 0 && total > 0) out += Slice("Autres", rest, "Autres : ${fmt(rest)} (${(rest / total * 100).roundToInt()} %)", Series.other())
    return out
}

/** Choix du dessin (petites pastilles). */
@Composable
fun KindPicker(value: ChartKind, options: List<ChartKind>, onChange: (ChartKind) -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(
        Modifier.clip(RoundedCornerShape(10.dp)).background(c.surfaceContainerHighest).padding(3.dp).horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        options.forEach { k ->
            val selected = k == value
            Text(
                k.label, fontSize = 13.sp, color = if (selected) c.onSurface else c.onSurfaceVariant,
                fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                modifier = Modifier.clip(RoundedCornerShape(8.dp))
                    .then(if (selected) Modifier.background(c.surfaceContainer).border(1.dp, c.outlineVariant, RoundedCornerShape(8.dp)) else Modifier)
                    .clickable { onChange(k) }.padding(horizontal = 11.dp, vertical = 6.dp),
            )
        }
    }
}

/** Anneau (camembert évidé). [selected] : part mise en avant ; un toucher en choisit une. */
@Composable
fun Donut(parts: List<Slice>, size: Int, selected: Int?, onSelect: (Int?) -> Unit, center: Pair<String, String>? = null) {
    val c = MaterialTheme.colorScheme
    val measurer = rememberTextMeasurer()
    val total = parts.sumOf { it.value }
    Canvas(
        Modifier.size(size.dp).pointerInput(parts) {
            detectTapGestures { pos ->
                val cx = this.size.width / 2f; val cy = this.size.height / 2f
                val dx = pos.x - cx; val dy = pos.y - cy
                val d = sqrt(dx * dx + dy * dy)
                val rOut = this.size.width / 2f
                if (d < rOut * 0.5f || d > rOut || total <= 0) { onSelect(null); return@detectTapGestures }
                var a = Math.toDegrees(atan2(dx.toDouble(), -dy.toDouble())).toFloat()
                if (a < 0) a += 360f
                var acc = 0f
                val i = parts.indexOfFirst { acc += (it.value / total * 360).toFloat(); a <= acc }
                onSelect(if (i == selected) null else i.takeIf { it >= 0 })
            }
        },
    ) {
        val w = this.size.width
        val stroke = w * 0.17f
        val inset = stroke / 2f + 6f
        if (total <= 0) {
            drawCircle(c.surfaceContainerHighest, radius = w / 2f - inset, style = Stroke(stroke))
            return@Canvas
        }
        val gap = if (parts.size > 1) 1.6f else 0f
        var start = -90f
        parts.forEachIndexed { i, s ->
            val sweep = (s.value / total * 360).toFloat()
            val grow = if (i == selected) 6f else 0f
            val color = if (selected == null || selected == i) s.color else s.color.copy(alpha = 0.45f)
            if (sweep - gap > 0.2f) {
                drawArc(color, start + gap / 2, sweep - gap, useCenter = false,
                    topLeft = Offset(inset - grow / 2, inset - grow / 2), size = Size(w - 2 * inset + grow, w - 2 * inset + grow), style = Stroke(stroke + grow))
            }
            start += sweep
        }
        center?.let { (big, small) ->
            val b = measurer.measure(big, TextStyle(fontSize = (size / 9).coerceIn(13, 19).sp, fontWeight = FontWeight.SemiBold, color = c.onSurface))
            val s = measurer.measure(small, TextStyle(fontSize = 11.sp, color = c.onSurfaceVariant))
            drawText(b, topLeft = Offset((w - b.size.width) / 2f, w / 2f - b.size.height + 2f))
            drawText(s, topLeft = Offset((w - s.size.width) / 2f, w / 2f + 2f))
        }
    }
}

/** Petit carré de couleur (légende). */
@Composable
fun Swatch(color: Color) = Box(Modifier.size(11.dp).clip(RoundedCornerShape(3.dp)).background(color))

/**
 * Un graphique dessiné selon [kind]. Un toucher (ou un glissé) affiche la valeur ; quand la barre
 * correspond à un jour ou un mois, « Voir le détail » y mène ([onOpen] reçoit sa date).
 */
@Composable
fun ChartView(chart: Chart, kind: ChartKind, onOpen: (String) -> Unit) {
    val c = MaterialTheme.colorScheme
    var selected by remember(chart, kind) { mutableStateOf<Int?>(null) }

    if (kind == ChartKind.PIE) {
        val parts = slices(chart.bars.map { Triple(it.label, it.value, it.tooltip) }, 0.0) { chart.format(it) }
        val total = parts.sumOf { it.value }
        Text(selected?.let { parts.getOrNull(it)?.tooltip } ?: "Touche une part pour voir le détail", fontSize = 13.5.sp,
            color = if (selected != null) c.onSurface else c.onSurfaceVariant, modifier = Modifier.heightIn(min = 20.dp))
        Spacer(Modifier.height(8.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Donut(parts, 150, selected, { selected = it }, chart.format(total) to "au total")
            Spacer(Modifier.width(16.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                parts.forEachIndexed { i, s ->
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.clickable { selected = if (selected == i) null else i }) {
                        Swatch(s.color)
                        Text("  ${s.label}", fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                        Text("  ${(s.value / total.coerceAtLeast(1e-9) * 100).roundToInt()} %", fontSize = 13.sp, color = c.onSurfaceVariant)
                    }
                }
            }
        }
        return
    }

    val color = Series.color(chart.color)
    val measurer = rememberTextMeasurer()
    val labelStyle = TextStyle(fontSize = 10.5.sp, color = c.onSurfaceVariant)
    val bars = chart.bars
    val n = bars.size.coerceAtLeast(1)
    val sel = selected?.let { bars.getOrNull(it) }
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().heightIn(min = 36.dp)) {
        Text(sel?.tooltip ?: "Touche ou fais glisser pour voir les valeurs", fontSize = 13.5.sp,
            color = if (sel != null) c.onSurface else c.onSurfaceVariant, modifier = Modifier.weight(1f))
        if (sel?.date != null && !sel.empty) TextButton(onClick = { onOpen(sel.date) }) { Text("Voir le détail") }
    }
    Canvas(
        Modifier.fillMaxWidth().height(190.dp)
            .pointerInput(chart, kind) {
                val g = 40.dp.toPx()
                detectTapGestures { pos -> selected = indexAt(pos.x - g, this.size.width - g, n) }
            }
            .pointerInput(chart, kind) {
                val g = 40.dp.toPx()
                detectHorizontalDragGestures { change, _ -> selected = indexAt(change.position.x - g, this.size.width - g, n) }
            },
    ) {
        val gutter = 40.dp.toPx()
        val bottomPad = 20.dp.toPx()
        val left = gutter; val right = size.width; val top = 8.dp.toPx(); val bottom = size.height - bottomPad
        val present = bars.filter { !it.empty }.map { it.value }
        val trend = (kind == ChartKind.LINE || kind == ChartKind.CURVE) && chart.goal == null
        var lo: Double; var hi: Double
        if (trend && present.isNotEmpty()) {
            val mn = present.min(); val mx = present.max()
            val pad = ((mx - mn) * 0.15).coerceAtLeast(if (chart.decimals == 0) 1.0 else 0.5)
            lo = if (mn >= 0) (mn - pad).coerceAtLeast(0.0) else mn - pad; hi = mx + pad
        } else {
            lo = 0.0; hi = (present.maxOrNull() ?: 0.0).coerceAtLeast((chart.goal ?: 0.0) * 1.1).coerceAtLeast(1e-9) * 1.05
        }
        val step = niceStep((hi - lo) / 3)
        lo = floor(lo / step) * step; hi = ceil(hi / step) * step
        fun y(v: Double) = (bottom - ((v - lo) / (hi - lo)) * (bottom - top)).toFloat()
        val slot = (right - left) / n
        fun x(i: Int) = left + slot * (i + 0.5f)

        // Repères et graduations
        val ticks = ((hi - lo) / step).roundToInt()
        for (k in 0..ticks) {
            val v = lo + step * k
            val yy = y(v)
            if (k > 0) drawLine(c.surfaceContainerHighest, Offset(left, yy), Offset(right, yy), 1.dp.toPx())
            val t = measurer.measure(num(v, if (step < 1) 1 else 0), labelStyle)
            drawText(t, topLeft = Offset(left - 6.dp.toPx() - t.size.width, yy - t.size.height / 2f))
        }
        drawLine(c.outlineVariant, Offset(left, bottom), Offset(right, bottom), 1.dp.toPx())

        when (kind) {
            ChartKind.BARS -> {
                val bw = (slot * 0.66f).coerceIn(2f, 30.dp.toPx())
                bars.forEachIndexed { i, b ->
                    val bx = x(i) - bw / 2
                    if (b.empty) {
                        drawLine(c.surfaceContainerHighest, Offset(bx, bottom - 1), Offset(bx + bw, bottom - 1), 2.dp.toPx())
                    } else {
                        val yy = y(b.value).coerceAtMost(bottom - 2)
                        val col = if (selected == null || selected == i) color else color.copy(alpha = 0.4f)
                        val r = (bw / 2).coerceAtMost(4.dp.toPx())
                        val path = Path().apply {
                            addRoundRect(androidx.compose.ui.geometry.RoundRect(bx, yy, bx + bw, bottom, topLeftCornerRadius = CornerRadius(r), topRightCornerRadius = CornerRadius(r)))
                        }
                        drawPath(path, col)
                    }
                }
            }
            else -> {
                val pts = bars.mapIndexedNotNull { i, b -> if (b.empty) null else i to Offset(x(i), y(b.value)) }
                val path = Path()
                if (pts.isNotEmpty()) {
                    path.moveTo(pts[0].second.x, pts[0].second.y)
                    for (k in 0 until pts.size - 1) {
                        val p1 = pts[k].second; val p2 = pts[k + 1].second
                        if (kind == ChartKind.CURVE && pts.size > 2) {
                            val p0 = pts[(k - 1).coerceAtLeast(0)].second
                            val p3 = pts[(k + 2).coerceAtMost(pts.size - 1)].second
                            val c1 = Offset(p1.x + (p2.x - p0.x) / 6f, (p1.y + (p2.y - p0.y) / 6f).coerceIn(top, bottom))
                            val c2 = Offset(p2.x - (p3.x - p1.x) / 6f, (p2.y - (p3.y - p1.y) / 6f).coerceIn(top, bottom))
                            path.cubicTo(c1.x, c1.y, c2.x, c2.y, p2.x, p2.y)
                        } else path.lineTo(p2.x, p2.y)
                    }
                    if (kind == ChartKind.AREA && pts.size > 1) {
                        val fill = Path().apply {
                            addPath(path)
                            lineTo(pts.last().second.x, bottom); lineTo(pts.first().second.x, bottom); close()
                        }
                        drawPath(fill, color.copy(alpha = 0.22f))
                    }
                    drawPath(path, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round))
                }
                selected?.let { s -> drawLine(c.outlineVariant, Offset(x(s), top), Offset(x(s), bottom), 1.dp.toPx()) }
                val few = pts.size <= 40
                pts.forEach { (i, p) ->
                    if (i == selected) {
                        drawCircle(color, 5.5.dp.toPx(), p)
                        drawCircle(c.surfaceContainer, 5.5.dp.toPx(), p, style = Stroke(2.dp.toPx()))
                    } else if (few && kind != ChartKind.AREA) drawCircle(color, 3.dp.toPx(), p)
                }
            }
        }
        fun dashed(yy: Float, text: String) {
            drawLine(c.onSurfaceVariant, Offset(left, yy), Offset(right, yy), 1.2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 5.dp.toPx())))
            val t = measurer.measure(text, labelStyle)
            drawText(t, topLeft = Offset(right - t.size.width, yy - t.size.height - 2.dp.toPx()))
        }
        chart.goal?.let { dashed(y(it), "objectif ${num(it, 0)}") }
        chart.average?.takeIf { it in lo..hi }?.let { a ->
            if (chart.goal == null || abs(y(chart.goal) - y(a)) > 14.dp.toPx()) dashed(y(a), "moyenne ${chart.format(a)}")
        }
        // Étiquettes : toutes si elles tiennent, sinon la première puis une sur cinq
        val dense = bars.count { it.label.isNotEmpty() } > 14
        var lastRight = Float.NEGATIVE_INFINITY
        bars.forEachIndexed { i, b ->
            if (b.label.isEmpty() || (dense && !(i == 0 || (i + 1) % 5 == 0))) return@forEachIndexed
            val t = measurer.measure(b.label, labelStyle)
            val lx = x(i) - t.size.width / 2f
            if (lx < lastRight + 4.dp.toPx()) return@forEachIndexed
            lastRight = lx + t.size.width
            drawText(t, topLeft = Offset(lx, size.height - t.size.height))
        }
    }
}

/** Barre sous le doigt ([x] et [width] mesurés depuis le bord gauche du tracé). */
private fun indexAt(x: Float, width: Float, n: Int): Int? = if (width <= 0f) null else ((x / width) * n).toInt().coerceIn(0, n - 1)

/** Une section : lignes avec valeur, note et part ; en camembert si c'est une répartition. */
@Composable
fun SectionView(s: Section) {
    val c = MaterialTheme.colorScheme
    Card {
        Row(verticalAlignment = Alignment.Bottom) {
            Text(s.title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        }
        s.subtitle?.let { Text(it, fontSize = 12.5.sp, color = c.onSurfaceVariant) }
        Spacer(Modifier.height(10.dp))
        if (s.rows.isEmpty()) {
            Text("Rien à afficher", color = c.onSurfaceVariant)
            return@Card
        }
        var selected by remember(s) { mutableStateOf<Int?>(null) }
        val colors: List<Color>
        if (s.pie) {
            val parts = slices(s.rows.map { Triple(it.label, it.amount ?: 0.0, "${it.label} : ${it.value}") }, s.other ?: 0.0) { "" }
            val total = parts.sumOf { it.value }
            val shown = parts.map { if (it.label == "Autres") it.copy(tooltip = "Autres : ${(it.value / total.coerceAtLeast(1e-9) * 100).roundToInt()} %") else it }
            colors = s.rows.map { r -> shown.firstOrNull { it.label == r.label }?.color ?: Series.other() }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { Donut(shown, 150, selected, { selected = it }) }
            Text(selected?.let { shown.getOrNull(it)?.tooltip } ?: "Touche une part pour voir le détail", fontSize = 13.sp,
                color = if (selected != null) c.onSurface else c.onSurfaceVariant, modifier = Modifier.fillMaxWidth().padding(top = 6.dp, bottom = 10.dp),
                textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        } else {
            val col = Series.color(s.color)
            colors = s.rows.map { col }
        }
        s.rows.forEachIndexed { i, r ->
            if (i > 0) Spacer(Modifier.height(10.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (s.pie) { Swatch(colors[i]); Spacer(Modifier.width(8.dp)) }
                Text(r.label, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(r.value, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 10.dp))
            }
            r.note?.let { Text(it, fontSize = 12.5.sp, color = c.onSurfaceVariant) }
            r.share?.let { share ->
                Box(Modifier.padding(top = 5.dp).fillMaxWidth().height(5.dp).clip(CircleShape).background(c.surfaceContainerHighest)) {
                    Box(Modifier.fillMaxWidth(share.coerceIn(0f, 1f)).height(5.dp).clip(CircleShape).background(colors[i]))
                }
            }
        }
    }
}
