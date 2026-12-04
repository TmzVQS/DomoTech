package app.entrepot.stats

import app.entrepot.data.Bar
import app.entrepot.data.Chart
import app.entrepot.data.ChartKind
import app.entrepot.data.Period
import app.entrepot.data.Row
import app.entrepot.data.Section
import java.math.BigDecimal
import java.math.RoundingMode
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.ChronoUnit
import java.time.temporal.TemporalAdjusters
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.sign

/*
 * Calculs des statistiques, portés du code de l'ordinateur (bureau/src/stats/mod.rs) pour lire les
 * sauvegardes directement sur le téléphone. Les tests comparent les rapports à ceux de l'ordinateur
 * (src/test/resources/reference) : toute modification doit être faite des deux côtés.
 */

val MONTHS = listOf("janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre")
private val MONTHS_SHORT = listOf("janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")
private val WEEKDAYS = listOf("Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche")
private val WEEKDAYS_SHORT = listOf("lun", "mar", "mer", "jeu", "ven", "sam", "dim")

fun month(m: Int) = MONTHS[(m.coerceIn(1, 12)) - 1]
fun monthShort(m: Int) = MONTHS_SHORT[(m.coerceIn(1, 12)) - 1]
fun weekday(d: LocalDate) = WEEKDAYS[d.dayOfWeek.value - 1]
private fun weekdayShort(d: LocalDate) = WEEKDAYS_SHORT[d.dayOfWeek.value - 1]
fun capitalize(s: String) = s.replaceFirstChar { it.uppercase() }

/** Premier et dernier jour de la période qui contient [d]. */
fun Period.range(d: LocalDate): Pair<LocalDate, LocalDate> = when (this) {
    Period.DAY -> d to d
    Period.WEEK -> d.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).let { it to it.plusDays(6) }
    Period.MONTH -> d.withDayOfMonth(1).let { it to it.plusMonths(1).minusDays(1) }
    Period.YEAR -> d.withDayOfYear(1).let { it to it.withMonth(12).withDayOfMonth(31) }
}

fun Period.shift(d: LocalDate, n: Long): LocalDate = when (this) {
    Period.DAY -> d.plusDays(n)
    Period.WEEK -> d.plusWeeks(n)
    Period.MONTH -> d.plusMonths(n)
    Period.YEAR -> d.plusMonths(12 * n)
}

/** « avec la semaine d'avant » */
fun Period.previousLabel(): String = when (this) {
    Period.DAY -> "la veille"
    Period.WEEK -> "la semaine d'avant"
    Period.MONTH -> "le mois d'avant"
    Period.YEAR -> "l'année d'avant"
}

/** Titre de la période, comme sur l'ordinateur. */
fun Period.title(from: LocalDate, to: LocalDate): String = when (this) {
    Period.DAY -> "${weekday(from)} ${from.dayOfMonth} ${month(from.monthValue)} ${from.year}"
    Period.WEEK -> "Du ${from.dayOfMonth} ${monthShort(from.monthValue)} au ${to.dayOfMonth} ${monthShort(to.monthValue)} ${to.year}"
    Period.MONTH -> "${capitalize(month(from.monthValue))} ${from.year}"
    Period.YEAR -> from.year.toString()
}

/** Arrondi « loin de zéro » (comme `f64::round` en Rust). */
fun rround(x: Double): Double = sign(x) * floor(abs(x) + 0.5)

/** Nombre entier issu d'un arrondi, écrit comme Rust écrit un f64 (« 12 », « -3 »). */
fun whole(x: Double): String = rround(x).let { if (it == 0.0) "0" else it.toLong().toString() }

/** Nombre lisible : « 1 720 », « 4,4 » (même arrondi que l'ordinateur). */
fun num(v: Double, decimals: Int): String {
    val s = BigDecimal(v).setScale(decimals, RoundingMode.HALF_EVEN).toPlainString()
    val neg = s.startsWith("-")
    val body = s.removePrefix("-")
    val int = body.substringBefore('.')
    val frac = body.substringAfter('.', "")
    val grouped = StringBuilder()
    int.forEachIndexed { i, c ->
        if (i > 0 && (int.length - i) % 3 == 0) grouped.append(' ')
        grouped.append(c)
    }
    return (if (neg) "-" else "") + grouped + if (frac.isNotEmpty()) ",$frac" else ""
}

/** Variation relative (−0,12 = −12 %). */
fun change(now: Double?, before: Double?): Double? =
    if (now != null && before != null && abs(before) > 1e-9) now / before - 1 else null

/** Un multiple lisible : « 3,5 », « 4 » (pas « 4,0 »), « 29 ». */
fun times(x: Double): String {
    val one = rround(x * 10)
    return if (x < 10 && one % 10 != 0.0) num(one / 10, 1) else num(x, 0)
}

/** « , 12 % de moins que la semaine d'avant » ; au-delà du double : « , 3,5 fois plus que… ». */
fun compared(c: Double, period: Period): String =
    if (c >= 1.0) ", ${times(1 + c)} fois plus que ${period.previousLabel()}"
    else ", ${whole(abs(c) * 100)} % de ${if (c > 0) "plus" else "moins"} que ${period.previousLabel()}"

/** Couleurs des séries (même ordre que l'ordinateur). */
object Color {
    const val BLUE = 0
    const val ORANGE = 1
    const val AQUA = 2
    const val YELLOW = 3
    const val MAGENTA = 4
    const val GREEN = 5
    const val VIOLET = 6
    const val RED = 7
}

/** Évolution dans le temps : barres, ligne, courbe ou aire. */
fun series(title: String, bars: List<Bar>, kind: ChartKind, color: Int, unit: String, decimals: Int): Chart {
    val present = bars.filter { !it.empty }.map { it.value }
    val average = if (present.size >= 2) present.sum() / present.size else null
    val kinds = listOf(kind) + listOf(ChartKind.BARS, ChartKind.LINE, ChartKind.CURVE, ChartKind.AREA).filter { it != kind }
    return Chart(title, bars, null, kind, kinds, color, unit, decimals, average)
}

/** Parts d'un tout : camembert ou barres. */
fun parts(title: String, bars: List<Bar>, kind: ChartKind, unit: String, decimals: Int): Chart {
    val kinds = if (kind == ChartKind.PIE) listOf(ChartKind.PIE, ChartKind.BARS) else listOf(ChartKind.BARS, ChartKind.PIE)
    return Chart(title, bars, null, kind, kinds, 0, unit, decimals, null)
}

fun row(label: String, value: String, share: Float? = null, note: String? = null, amount: Double? = null) = Row(label, value, share, note, amount)

fun section(title: String, subtitle: String?, color: Int, rows: List<Row>, pie: Boolean = false, other: Double = 0.0) =
    Section(title, subtitle, rows, color, pie, if (pie && other > 0) other else null)

/** Barres de la période : jours (semaine, mois) ou mois (année, moyenne par jour). */
fun dayBars(period: Period, from: LocalDate, to: LocalDate, today: LocalDate, value: (LocalDate) -> Double?, unit: String, decimals: Int): List<Bar> =
    if (period == Period.YEAR) (0L until 12L).map { m ->
        val first = from.plusMonths(m)
        val last = first.plusMonths(1).minusDays(1)
        var sum = 0.0
        var n = 0
        var d = first
        while (!d.isAfter(last) && !d.isAfter(today)) {
            value(d)?.let { sum += it; n++ }
            d = d.plusDays(1)
        }
        val avg = if (n > 0) sum / n else 0.0
        val name = capitalize(month(first.monthValue))
        Bar(monthShort(first.monthValue).trimEnd('.'), avg,
            if (n > 0) "$name : ${num(avg, decimals)} $unit par jour en moyenne ($n jours)" else "$name : rien",
            first.toString(), n == 0)
    } else {
        val out = ArrayList<Bar>()
        var d = from
        while (!d.isAfter(to)) {
            val v = if (!d.isAfter(today)) value(d) else null
            out += Bar(if (period == Period.WEEK) weekdayShort(d) else d.dayOfMonth.toString(), v ?: 0.0,
                if (v != null) "${weekday(d)} ${d.dayOfMonth} ${month(d.monthValue)} : ${num(v, decimals)} $unit"
                else "${weekday(d)} ${d.dayOfMonth} ${month(d.monthValue)} : rien",
                d.toString(), v == null)
            d = d.plusDays(1)
        }
        out
    }

/** Nombre de jours entre deux dates, bornes comprises (0 si [end] est avant [from]). */
fun daysBetween(from: LocalDate, end: LocalDate): Int = if (end.isBefore(from)) 0 else ChronoUnit.DAYS.between(from, end).toInt() + 1

fun plural(n: Int, s: String = "s") = if (n > 1) s else ""
