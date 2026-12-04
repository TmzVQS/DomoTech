package app.entrepot.stats

import app.entrepot.data.Bar
import app.entrepot.data.ChartKind
import app.entrepot.data.Kpi
import app.entrepot.data.Period
import app.entrepot.data.Report
import app.entrepot.data.Row
import app.entrepot.data.Section
import org.json.JSONObject
import java.time.LocalDate
import java.util.TreeMap
import kotlin.math.abs

/** Statistiques NutriFood, lues dans une sauvegarde `nutrifood-sauvegarde` (port de bureau/src/stats/nutrifood.rs). */
object NutriFood {
    private val MEALS = listOf("Petit-déjeuner", "Déjeuner", "Dîner", "Collations")

    data class Nutrients(
        val kcal: Double? = null, val proteins: Double? = null, val carbs: Double? = null, val sugars: Double? = null,
        val fat: Double? = null, val saturated: Double? = null, val fiber: Double? = null, val salt: Double? = null,
    ) {
        operator fun plus(o: Nutrients) = Nutrients(add(kcal, o.kcal), add(proteins, o.proteins), add(carbs, o.carbs), add(sugars, o.sugars),
            add(fat, o.fat), add(saturated, o.saturated), add(fiber, o.fiber), add(salt, o.salt))
    }

    private fun add(a: Double?, b: Double?): Double? = if (a == null && b == null) null else (a ?: 0.0) + (b ?: 0.0)

    data class Entry(val day: LocalDate, val meal: Int, val name: String, val values: Nutrients, val recipe: Boolean)
    data class Goals(val kcal: Double, val proteins: Double, val carbs: Double, val fat: Double)
    data class Data(val entries: List<Entry>, val weights: List<Pair<LocalDate, Double>>, val goals: Goals)

    /** « Tajine (×2) » → « Tajine » */
    fun foodName(name: String): String {
        val i = name.lastIndexOf(" (×")
        return if (i >= 0 && name.endsWith(")")) name.substring(0, i).trim() else name.trim()
    }

    private fun JSONObject.num(k: String): Double? = if (has(k) && !isNull(k)) optDouble(k).takeIf { !it.isNaN() } else null

    fun parse(text: String): Data {
        val v = JSONObject(text)
        require(v.optString("type") == "nutrifood-sauvegarde") { "Ce fichier n'est pas une sauvegarde NutriFood." }
        val tables = v.optJSONObject("tables") ?: JSONObject()
        val entries = ArrayList<Entry>()
        tables.optJSONArray("journal")?.let { a ->
            for (i in 0 until a.length()) {
                val e = a.optJSONObject(i) ?: continue
                val day = runCatching { LocalDate.parse(e.getString("day")) }.getOrNull() ?: continue
                val values = runCatching { JSONObject(e.getString("json")) }.getOrNull()?.let {
                    Nutrients(it.num("kcal"), it.num("p"), it.num("g"), it.num("s"), it.num("l"), it.num("ags"), it.num("f"), it.num("sel"))
                } ?: Nutrients()
                entries += Entry(day, e.optLong("meal", 0).coerceIn(0, 3).toInt(), if (e.isNull("name")) "?" else e.optString("name", "?"), values,
                    e.optString("source").startsWith("recette:"))
            }
        }
        val sorted = entries.sortedBy { it.day }
        val weights = ArrayList<Pair<LocalDate, Double>>()
        tables.optJSONArray("weight")?.let { a ->
            for (i in 0 until a.length()) {
                val w = a.optJSONObject(i) ?: continue
                val d = runCatching { LocalDate.parse(w.getString("day")) }.getOrNull() ?: continue
                val kg = w.num("kg") ?: continue
                weights += d to kg
            }
        }
        val obj = v.optJSONObject("reglages")?.optJSONObject("objectifs")
        fun goal(k: String, def: Double) = obj?.optJSONObject(k)?.num("v") ?: def
        return Data(sorted, weights.sortedBy { it.first }, Goals(goal("kcal", 2000.0), goal("p", 75.0), goal("g", 250.0), goal("l", 70.0)))
    }

    private class Numbers(val logged: Int, val days: Int, val avg: Nutrients, val byDay: TreeMap<LocalDate, Nutrients>,
        val kcalByMeal: DoubleArray, val distinct: Int, val recipes: Int, val partial: List<LocalDate>)

    /** Une journée sous la moitié de l'objectif de calories est sans doute notée à moitié (repas oublié). */
    const val PARTIAL_SHARE = 0.5

    /** [skipPartial] : les journées incomplètes ne comptent pas dans les moyennes (sauf si toutes le sont). */
    private fun numbers(d: Data, from: LocalDate, to: LocalDate, today: LocalDate, skipPartial: Boolean): Numbers {
        val end = minOf(to, today)
        val byDay = TreeMap<LocalDate, Nutrients>()
        val kcalByMeal = DoubleArray(4)
        val names = HashSet<String>()
        var recipes = 0
        for (e in d.entries) {
            if (e.day.isBefore(from) || e.day.isAfter(end)) continue
            byDay[e.day] = (byDay[e.day] ?: Nutrients()) + e.values
            kcalByMeal[e.meal] += e.values.kcal ?: 0.0
            names += foodName(e.name).lowercase()
            if (e.recipe) recipes++
        }
        byDay.entries.removeIf { (it.value.kcal ?: 0.0) <= 0.0 }
        val logged = byDay.size
        val partial = byDay.filter { (day, n) -> day.isBefore(today) && (n.kcal ?: 0.0) < d.goals.kcal * PARTIAL_SHARE }.keys.toList()
        if (skipPartial && partial.size < logged) partial.forEach { byDay.remove(it) }
        val n = byDay.size
        fun avgOf(sel: (Nutrients) -> Double?): Double? =
            if (n == 0 || byDay.values.all { sel(it) == null }) null else byDay.values.sumOf { sel(it) ?: 0.0 } / n
        val avg = Nutrients(avgOf { it.kcal }, avgOf { it.proteins }, avgOf { it.carbs }, avgOf { it.sugars }, avgOf { it.fat },
            avgOf { it.saturated }, avgOf { it.fiber }, avgOf { it.salt })
        return Numbers(logged, daysBetween(from, end), avg, byDay, kcalByMeal, names.size, recipes, partial)
    }

    /** [keepPartial] : compter aussi les journées incomplètes dans les moyennes (réglage). */
    fun report(d: Data, period: Period, anchor: LocalDate, today: LocalDate, keepPartial: Boolean = false): Report {
        val (from, to) = period.range(anchor)
        val (pf, pt) = period.range(period.shift(anchor, -1))
        val skip = !keepPartial && period != Period.DAY
        val cur = numbers(d, from, to, today, skip)
        val prev = numbers(d, pf, pt, today, skip)
        val g = d.goals
        val perDay = if (period == Period.DAY) "" else " / jour"
        val recap = ArrayList<String>()
        val kpis = ArrayList<Kpi>()
        val charts = ArrayList<app.entrepot.data.Chart>()
        val sections = ArrayList<Section>()
        if (cur.logged == 0) return Report(listOf("Rien de noté sur cette période."), emptyList(), emptyList(), emptyList())

        kpis += Kpi("Calories", num(cur.avg.kcal ?: 0.0, 0), "kcal$perDay", change(cur.avg.kcal, prev.avg.kcal), 0)
        kpis += Kpi("Protéines", num(cur.avg.proteins ?: 0.0, 0), "g$perDay", change(cur.avg.proteins, prev.avg.proteins), 1)
        if (period != Period.DAY) {
            kpis += Kpi("Jours notés", "${cur.logged}/${cur.days}", "", null, 0)
            val onTarget = cur.byDay.values.count { val k = it.kcal ?: 0.0; k >= g.kcal * 0.9 && k <= g.kcal * 1.1 }
            kpis += Kpi("Dans l'objectif", onTarget.toString(), if (onTarget > 1) "jours" else "jour", null, 0)
        }

        if (period != Period.DAY) {
            recap += "Noté ${cur.logged} jour${plural(cur.logged)} sur ${cur.days} (${(100 * cur.logged) / maxOf(cur.days, 1)} %)."
            val p = cur.partial.size
            if (p > 0) {
                val s = plural(p)
                val days = cur.partial.take(5).map { "${it.dayOfMonth} ${monthShort(it.monthValue)}" }.toMutableList()
                if (p > 5) days += "…"
                val counted = if (!skip || p == cur.logged) "comptée$s quand même dans les moyennes" else "pas comptée$s dans les moyennes"
                recap += "$p journée$s incomplète$s, sous la moitié de l'objectif (${days.joinToString(", ")}) : $counted."
            }
        }
        cur.avg.kcal?.let { k ->
            val ch = change(cur.avg.kcal, prev.avg.kcal)?.takeIf { abs(it) >= 0.03 }
            recap += "${num(k, 0)} kcal${if (period == Period.DAY) "" else " par jour en moyenne"}" +
                (ch?.let { compared(it, period) } ?: "") +
                " (objectif ${num(g.kcal, 0)})."
        }
        cur.avg.proteins?.let { p -> recap += "Protéines : ${num(p, 0)} g${if (period == Period.DAY) "" else " par jour"} pour un objectif de ${num(g.proteins, 0)} g." }
        cur.avg.fiber?.takeIf { it < 18.0 }?.let { recap += "Fibres : ${num(it, 0)} g, loin des 30 g conseillés." }
        cur.avg.salt?.takeIf { it > 5.0 }?.let { recap += "Sel : ${num(it, 1)} g, au-dessus des 5 g conseillés." }
        val before = d.entries.filter { it.day.isBefore(from) }.map { foodName(it.name).lowercase() }.toHashSet()
        val newFoods = ArrayList<String>()
        for (e in d.entries) {
            if (e.day.isBefore(from) || e.day.isAfter(to)) continue
            val n = foodName(e.name)
            if (n.lowercase() !in before && newFoods.none { it.equals(n, ignoreCase = true) }) newFoods += n
        }
        if (period != Period.DAY) {
            recap += "${cur.distinct} aliment${plural(cur.distinct)} différent${plural(cur.distinct)}" +
                (if (newFoods.isEmpty()) "" else ", dont ${newFoods.size} jamais noté${plural(newFoods.size)} avant") + "."
        }
        if (cur.recipes > 0) recap += "${cur.recipes} recette${plural(cur.recipes)} mangée${plural(cur.recipes)}."
        val wIn = d.weights.filter { !it.first.isBefore(from) && !it.first.isAfter(to) }
        val wStart = d.weights.lastOrNull { it.first.isBefore(from) } ?: wIn.firstOrNull()
        val wEnd = wIn.lastOrNull()
        if (wStart != null && wEnd != null && wStart.first != wEnd.first) {
            val dl = wEnd.second - wStart.second
            recap += "Poids : de ${num(wStart.second, 1)} à ${num(wEnd.second, 1)} kg (${if (dl > 0) "+" else if (dl < 0) "−" else ""}${num(abs(dl), 1)} kg)."
        }

        if (period != Period.DAY) {
            val all = numbers(d, from, to, today, false)
            charts += series(if (period == Period.YEAR) "Calories : moyenne par jour, mois par mois" else "Calories jour par jour",
                dayBars(period, from, to, today, { all.byDay[it]?.kcal }, "kcal", 0), ChartKind.BARS, Color.ORANGE, "kcal", 0).copy(goal = g.kcal)
        }
        val energy = listOf("Protéines" to (cur.avg.proteins ?: 0.0) * 4.0, "Glucides" to (cur.avg.carbs ?: 0.0) * 4.0, "Lipides" to (cur.avg.fat ?: 0.0) * 9.0)
        val energyTotal = energy.sumOf { it.second }
        if (energyTotal > 0.0) {
            charts += parts("D'où viennent les calories${if (period == Period.DAY) "" else " (moyenne par jour)"}",
                energy.map { (l, k) -> Bar(l, k, "$l : ${num(k, 0)} kcal, soit ${whole(k / energyTotal * 100)} %", null, k <= 0.0) },
                ChartKind.PIE, "kcal", 0)
        }
        if (period != Period.DAY && wIn.size >= 2) {
            charts += series("Poids", wIn.map { (day, kg) -> Bar("${day.dayOfMonth}/${day.monthValue}", kg, "${day.dayOfMonth} ${month(day.monthValue)} : ${num(kg, 1)} kg", day.toString(), false) },
                ChartKind.CURVE, Color.VIOLET, "kg", 1)
        }

        fun macroRow(label: String, v: Double?, goal: Double, p: Double?) = row(label, "${num(v ?: 0.0, 0)} / ${num(goal, 0)} g",
            share = ((v ?: 0.0) / goal).coerceIn(0.0, 1.0).toFloat(),
            note = change(v, p)?.let { c -> if (rround(c * 100) == 0.0) "stable vs ${period.previousLabel()}" else "${if (c > 0) "+" else "−"}${whole(abs(c) * 100)} % vs ${period.previousLabel()}" })
        sections += section("Protéines, glucides, lipides", if (period == Period.DAY) null else "moyenne par jour noté, par rapport à l'objectif", Color.BLUE, listOf(
            macroRow("Protéines", cur.avg.proteins, g.proteins, prev.avg.proteins),
            macroRow("Glucides", cur.avg.carbs, g.carbs, prev.avg.carbs),
            macroRow("Lipides", cur.avg.fat, g.fat, prev.avg.fat)))
        fun reference(label: String, v: Double?, limit: Double, atLeast: Boolean, dec: Int): Row {
            val status = when {
                v == null -> "pas de données"
                (atLeast && v >= limit) || (!atLeast && v <= limit) -> "bien"
                (atLeast && v >= limit * 0.7) || (!atLeast && v <= limit * 1.2) -> "presque"
                else -> if (atLeast) "trop peu" else "trop"
            }
            return row(label, "${v?.let { num(it, dec) } ?: "–"} g", note = "${if (atLeast) "au moins" else "au plus"} ${num(limit, dec)} g · $status")
        }
        sections += section("Repères", "ANSES, OMS", Color.AQUA, listOf(
            reference("Fibres", cur.avg.fiber, 30.0, true, 0),
            reference("Sucres", cur.avg.sugars, 50.0, false, 0),
            reference("Graisses saturées", cur.avg.saturated, 20.0, false, 0),
            reference("Sel", cur.avg.salt, 5.0, false, 1)))
        val totalMeal = cur.kcalByMeal.sum()
        sections += section("Répartition par repas", null, Color.BLUE, MEALS.mapIndexed { i, m ->
            val k = cur.kcalByMeal[i] / maxOf(cur.logged, 1)
            row(m, "${num(k, 0)} kcal$perDay", share = if (totalMeal > 0) (cur.kcalByMeal[i] / totalMeal).toFloat() else 0f,
                note = "${if (totalMeal > 0) whole(cur.kcalByMeal[i] / totalMeal * 100) else "0"} % des calories", amount = k)
        }, pie = true)
        val counts = LinkedHashMap<String, Pair<Int, Double>>()
        for (e in d.entries) {
            if (e.day.isBefore(from) || e.day.isAfter(to)) continue
            val n = foodName(e.name)
            val c = counts[n] ?: (0 to 0.0)
            counts[n] = (c.first + 1) to (c.second + (e.values.kcal ?: 0.0))
        }
        var byCount = counts.entries.map { it.key to it.value }.sortedWith(compareByDescending<Pair<String, Pair<Int, Double>>> { it.second.first }.thenBy { it.first })
        val max = (byCount.firstOrNull()?.second?.first ?: 1).toFloat()
        sections += section("Ce que tu manges le plus", null, Color.GREEN, byCount.take(8).map { (n, c) -> row(n, "${c.first} fois", share = c.first.toFloat() / max) })
        byCount = byCount.sortedByDescending { it.second.second }
        val kmax = maxOf(byCount.firstOrNull()?.second?.second ?: 1.0, 1.0)
        val ktotal = byCount.sumOf { it.second.second }
        val kshown = byCount.take(6).sumOf { it.second.second }
        sections += section("Ce qui apporte le plus de calories", null, Color.ORANGE,
            byCount.take(6).map { (n, c) -> row(n, "${num(c.second, 0)} kcal", share = (c.second / kmax).toFloat(), amount = c.second) },
            pie = true, other = ktotal - kshown)
        if (newFoods.isNotEmpty() && period != Period.DAY) {
            sections += section("Nouveaux aliments", "${newFoods.size} jamais noté${plural(newFoods.size)} avant", Color.MAGENTA,
                newFoods.take(15).map { row(it, "") })
        }
        return Report(recap, kpis, charts, sections)
    }
}
