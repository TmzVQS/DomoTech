package app.entrepot.ui

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.entrepot.EntrepotApp
import app.entrepot.data.ChartKind
import app.entrepot.data.Kpi
import app.entrepot.data.Period
import app.entrepot.data.Source
import app.entrepot.data.StatsCache
import app.entrepot.data.StatsJson
import app.entrepot.data.StatsPage
import java.io.IOException
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters
import kotlin.math.abs
import kotlin.math.roundToInt

// ---------------------------------------------------------------------- périodes (comme sur l'ordinateur)

private val MONTHS = listOf("janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre")
private val MONTHS_SHORT = listOf("janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")
private val DAYS = listOf("Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche")

private fun range(p: Period, d: LocalDate): Pair<LocalDate, LocalDate> = when (p) {
    Period.DAY -> d to d
    Period.WEEK -> d.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).let { it to it.plusDays(6) }
    Period.MONTH -> d.withDayOfMonth(1).let { it to it.plusMonths(1).minusDays(1) }
    Period.YEAR -> d.withDayOfYear(1).let { it to it.plusYears(1).minusDays(1) }
}

private fun shift(p: Period, d: LocalDate, n: Long): LocalDate = when (p) {
    Period.DAY -> d.plusDays(n)
    Period.WEEK -> d.plusWeeks(n)
    Period.MONTH -> d.plusMonths(n)
    Period.YEAR -> d.plusYears(n)
}

private fun title(p: Period, from: LocalDate, to: LocalDate): String = when (p) {
    Period.DAY -> "${DAYS[from.dayOfWeek.value - 1]} ${from.dayOfMonth} ${MONTHS[from.monthValue - 1]}"
    Period.WEEK -> "Du ${from.dayOfMonth} ${MONTHS_SHORT[from.monthValue - 1]} au ${to.dayOfMonth} ${MONTHS_SHORT[to.monthValue - 1]}"
    Period.MONTH -> MONTHS[from.monthValue - 1].replaceFirstChar { it.uppercase() } + " ${from.year}"
    Period.YEAR -> from.year.toString()
}

/** Ordre des applis, comme dans la fenêtre de l'ordinateur. */
private val APPS = listOf(Source.NUTRIFOOD, Source.MELODYX, Source.MONIVIE)

// ---------------------------------------------------------------------- écran

@Composable
fun StatsScreen(app: EntrepotApp, onBack: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val cache = remember { StatsCache(app) }
    var sourceId by rememberSaveable { mutableStateOf(Source.NUTRIFOOD.id) }
    var periodId by rememberSaveable { mutableStateOf(Period.WEEK.id) }
    val today = LocalDate.now()
    var anchorText by rememberSaveable { mutableStateOf(today.toString()) }
    var reload by remember { mutableIntStateOf(0) }
    val source = Source.byId(sourceId) ?: Source.NUTRIFOOD
    val period = Period.byId(periodId)
    val anchor = runCatching { LocalDate.parse(anchorText) }.getOrDefault(today)
    val (from, to) = range(period, anchor)

    var page by remember { mutableStateOf<StatsPage?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    // Dessins choisis (gardés d'une fois sur l'autre)
    val kinds = remember { mutableStateMapOf<String, ChartKind>() }

    LaunchedEffect(sourceId, periodId, anchorText, reload) {
        loading = true
        error = null
        // Copie gardée : affichée tout de suite, remplacée dès que l'ordinateur répond
        page = cache.load(source.id, period, anchor.toString())
        try {
            val text = app.sync.stats(source.id, period.id, anchor.toString())
            page = StatsJson.parse(text, System.currentTimeMillis())
            cache.save(source.id, period, anchor.toString(), text)
        } catch (e: IOException) {
            error = e.message ?: "L'ordinateur ne répond pas."
        } catch (e: org.json.JSONException) {
            error = "Réponse illisible : mets à jour l'Entrepôt sur l'ordinateur."
        }
        loading = false
    }

    Column(Modifier.fillMaxSize()) {
        Bar("Statistiques", onBack) {
            IconButton(onClick = { reload++ }, enabled = !loading) { Icon(Icons.Rounded.Refresh, "Actualiser") }
        }
        Box(Modifier.fillMaxWidth().height(3.dp)) {
            if (loading) LinearProgressIndicator(Modifier.fillMaxWidth().height(3.dp))
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            Spacer(Modifier.height(8.dp))
            // Appli
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                APPS.forEach { s ->
                    val selected = s == source
                    Column(
                        Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(14.dp))
                            .background(if (selected) c.primaryContainer else c.surfaceContainer)
                            .border(1.dp, if (selected) c.primary.copy(alpha = 0.5f) else c.outlineVariant, RoundedCornerShape(14.dp))
                            .clickable { sourceId = s.id }.padding(vertical = 10.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Icon(s.icon(), null, tint = if (selected) c.onPrimaryContainer else c.onSurfaceVariant, modifier = Modifier.size(22.dp))
                        Text(s.label, fontSize = 13.5.sp, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (selected) c.onPrimaryContainer else c.onSurface)
                    }
                }
            }
            Spacer(Modifier.height(12.dp))
            // Période
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(c.surfaceContainerHighest).padding(3.dp)) {
                Period.entries.forEach { p ->
                    val selected = p == period
                    Text(p.label, textAlign = TextAlign.Center, fontSize = 14.sp,
                        fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                        color = if (selected) c.onSurface else c.onSurfaceVariant,
                        modifier = Modifier.weight(1f).clip(RoundedCornerShape(10.dp))
                            .then(if (selected) Modifier.background(c.surfaceContainer).border(1.dp, c.outlineVariant, RoundedCornerShape(10.dp)) else Modifier)
                            .clickable { periodId = p.id }.padding(vertical = 8.dp))
                }
            }
            // Navigation
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 6.dp)) {
                IconButton(onClick = { anchorText = shift(period, anchor, -1).toString() }) { Icon(Icons.AutoMirrored.Rounded.KeyboardArrowLeft, "Période précédente") }
                Text(title(period, from, to), fontSize = 17.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, modifier = Modifier.weight(1f))
                IconButton(onClick = { anchorText = minOf(shift(period, anchor, 1), today).toString() }, enabled = to < today) {
                    Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, "Période suivante")
                }
            }
            if (to < today) {
                TextButton(onClick = { anchorText = today.toString() }, modifier = Modifier.align(Alignment.CenterHorizontally)) { Text("Revenir à aujourd'hui") }
            }

            error?.let { msg ->
                Spacer(Modifier.height(8.dp))
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.surfaceContainerHighest).padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.CloudOff, null, tint = c.onSurfaceVariant)
                    Column(Modifier.padding(start = 12.dp).weight(1f)) {
                        Text(msg, fontSize = 14.sp)
                        page?.let {
                            Text("Voici les statistiques enregistrées ${DateUtils.getRelativeTimeSpanString(it.fetchedAt, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)}.",
                                fontSize = 13.sp, color = c.onSurfaceVariant)
                        }
                    }
                }
            }
            Spacer(Modifier.height(12.dp))

            val p = page
            if (p == null) {
                if (!loading && error == null) Text("Rien à afficher.", color = c.onSurfaceVariant)
                if (loading) Text("Calcul des statistiques sur l'ordinateur…", color = c.onSurfaceVariant, modifier = Modifier.padding(4.dp))
            } else {
                Report(app, p, kinds) { date ->
                    periodId = if (period == Period.YEAR) Period.MONTH.id else Period.DAY.id
                    anchorText = date
                }
                Text("D'après la dernière sauvegarde reçue par l'ordinateur : ${p.file}", fontSize = 12.5.sp, color = c.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 4.dp, vertical = 16.dp))
            }
        }
    }
}

@Composable
private fun Report(app: EntrepotApp, p: StatsPage, kinds: MutableMap<String, ChartKind>, onOpen: (String) -> Unit) {
    val c = MaterialTheme.colorScheme
    val r = p.report
    if (r.recap.isNotEmpty()) {
        Card {
            Text("En bref", fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(6.dp))
            r.recap.forEach { line ->
                Row(Modifier.padding(vertical = 3.dp)) {
                    Box(Modifier.padding(top = 7.dp).size(6.dp).clip(CircleShape).background(c.primary))
                    Text(line, fontSize = 14.5.sp, modifier = Modifier.padding(start = 10.dp))
                }
            }
        }
        Spacer(Modifier.height(12.dp))
    }
    r.kpis.chunked(2).forEach { pair ->
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            pair.forEach { k -> KpiCard(k, p.previous, Modifier.weight(1f).fillMaxHeight()) }
            if (pair.size == 1) Spacer(Modifier.weight(1f))
        }
        Spacer(Modifier.height(12.dp))
    }
    var all by remember(p.source, p.period) { mutableStateOf(false) }
    val first = 4
    r.charts.take(if (all) r.charts.size else first).forEach { ch ->
        val saved = kinds[ch.title] ?: app.store.chartKind(ch.title)?.let { ChartKind.byId(it) }
        val kind = saved?.takeIf { it in ch.kinds } ?: ch.kind
        Card {
            Text(ch.title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            if (ch.kinds.size > 1) {
                Spacer(Modifier.height(8.dp))
                KindPicker(kind, ch.kinds) {
                    kinds[ch.title] = it
                    app.store.setChartKind(ch.title, it.id)
                }
            }
            Spacer(Modifier.height(6.dp))
            ChartView(ch, kind, onOpen)
        }
        Spacer(Modifier.height(12.dp))
    }
    if (r.charts.size > first) {
        TextButton(onClick = { all = !all }, modifier = Modifier.fillMaxWidth()) {
            Text(if (all) "Afficher moins de graphiques" else "Afficher les ${r.charts.size - first} autres graphiques")
        }
        Spacer(Modifier.height(8.dp))
    }
    r.sections.forEach { s ->
        SectionView(s)
        Spacer(Modifier.height(12.dp))
    }
}

@Composable
private fun KpiCard(k: Kpi, previous: String, modifier: Modifier) {
    val c = MaterialTheme.colorScheme
    Card(modifier) {
        Text(k.label, fontSize = 13.sp, color = c.onSurfaceVariant)
        Row(verticalAlignment = Alignment.Bottom) {
            Text(k.value, fontSize = 24.sp, fontWeight = FontWeight.SemiBold)
            if (k.unit.isNotEmpty()) Text(" ${k.unit}", fontSize = 13.sp, color = c.onSurfaceVariant, modifier = Modifier.padding(bottom = 3.dp))
        }
        k.delta?.let { d ->
            val pct = (d * 100).roundToInt()
            val good = when (k.better) { 1 -> d > 0; -1 -> d < 0; else -> true }
            val color = when {
                pct == 0 || k.better == 0 -> c.onSurfaceVariant
                good -> goodColor()
                else -> c.error
            }
            Text(if (pct == 0) "stable vs $previous" else "${if (pct > 0) "+" else "−"}${abs(pct)} % vs $previous", fontSize = 12.sp, color = color)
        }
    }
}

@Composable
private fun goodColor() = if (MaterialTheme.colorScheme.background.let { 0.2126f * it.red + 0.7152f * it.green + 0.0722f * it.blue } < 0.5f) Palette.goodDark else Palette.good
