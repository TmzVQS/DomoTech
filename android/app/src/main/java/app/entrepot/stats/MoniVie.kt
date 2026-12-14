package app.entrepot.stats

import app.entrepot.data.Bar
import app.entrepot.data.ChartKind
import app.entrepot.data.Kpi
import app.entrepot.data.Period
import app.entrepot.data.Report
import app.entrepot.data.Section
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.math.BigDecimal
import java.math.RoundingMode
import java.nio.ByteBuffer
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.util.TreeMap
import java.util.zip.ZipInputStream
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import kotlin.math.abs

/**
 * Statistiques Moni-vie (port de bureau/src/stats/monivie.rs). La sauvegarde est chiffrée :
 * « MONIVIE1 » | itérations (4 octets) | sel (16) | IV (12) | AES-256-GCM (clé PBKDF2-HMAC-SHA256,
 * données associées « MONIVIE1 »), contenant un zip `info.json`, `prefs.json`, `monivie.db` (SQLite).
 */
object MoniVie {
    private val MAGIC = "MONIVIE1".toByteArray()
    private val DEFAULT_ORDER = listOf("manuel", "gps", "fichier", "withings", "hc", "apple", "sauvegarde", "calcul")
    private val HIGHLIGHTS = listOf("steps", "sleep_total", "weight", "hr_resting", "active_kcal", "hrv")

    sealed class Problem(message: String) : Exception(message) {
        class NotMonivie : Problem("Ce fichier n'est pas une sauvegarde Moni-vie ou Moni-sport.")
        class WrongPassword : Problem("Mot de passe incorrect (celui de Réglages › Sauvegarde, dans l'appli).")
        class Damaged(what: String) : Problem("Sauvegarde abîmée ou d'un format inconnu ($what).")
    }

    /** Déchiffre une sauvegarde : renvoie le zip. */
    fun decrypt(data: ByteArray, password: String): ByteArray {
        if (data.size <= MAGIC.size + 32 || !data.copyOfRange(0, 8).contentEquals(MAGIC)) throw Problem.NotMonivie()
        val it = ByteBuffer.wrap(data, 8, 4).int.toLong() and 0xffffffffL
        if (it !in 1_000..10_000_000) throw Problem.Damaged("itérations")
        val salt = data.copyOfRange(12, 28)
        val iv = data.copyOfRange(28, 40)
        val key = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(PBEKeySpec(password.toCharArray(), salt, it.toInt(), 256)).encoded
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, iv))
        cipher.updateAAD(MAGIC)
        return try { cipher.doFinal(data, 40, data.size - 40) } catch (e: AEADBadTagException) { throw Problem.WrongPassword() }
    }

    data class Workout(val sport: String, val start: ZonedDateTime, val minutes: Double, val distanceKm: Double?, val kcal: Double?, val ascent: Double? = null)
    /** [sport] : sauvegarde de Moni-sport (même format ; « edition » = « sport » dans info.json). */
    data class Data(val daily: Map<String, TreeMap<LocalDate, Double>>, val workouts: List<Workout>, val appVersion: String, val sport: Boolean = false)

    /** Une ligne de la table `daily`, une de `workouts` (lues par [Db]). */
    data class DailyRow(val metric: String, val day: String, val source: String, val value: Double)
    data class WorkoutRow(val sport: String, val start: Long, val end: Long, val distance: Double?, val kcal: Double?,
        val source: String = "", val ascent: Double? = null)

    /** Lecture de la base SQLite (Android dans l'appli, JDBC dans les tests). */
    fun interface Db {
        fun read(file: File): Pair<List<DailyRow>, List<WorkoutRow>>
    }

    /** Base lue avec le SQLite d'Android, en lecture seule. */
    val androidDb = Db { file ->
        val db = android.database.sqlite.SQLiteDatabase.openDatabase(file.path, null, android.database.sqlite.SQLiteDatabase.OPEN_READONLY)
        db.use {
            val daily = ArrayList<DailyRow>()
            it.rawQuery("SELECT metric, day, source, value FROM daily", null).use { c ->
                while (c.moveToNext()) if (!c.isNull(0) && !c.isNull(1) && !c.isNull(2) && !c.isNull(3)) daily += DailyRow(c.getString(0), c.getString(1), c.getString(2), c.getDouble(3))
            }
            val workouts = ArrayList<WorkoutRow>()
            // Moni-vie 1.4 : colonnes « source » et « ascent » en plus
            for (q in listOf("SELECT sport, start, end_time, distance, kcal, source, ascent FROM workouts ORDER BY start",
                "SELECT sport, start, end_time, distance, kcal, source, NULL FROM workouts ORDER BY start")) {
                val ok = runCatching {
                    it.rawQuery(q, null).use { c ->
                        while (c.moveToNext()) if (!c.isNull(0) && !c.isNull(1) && !c.isNull(2))
                            workouts += WorkoutRow(c.getString(0), c.getLong(1), c.getLong(2), if (c.isNull(3)) null else c.getDouble(3),
                                if (c.isNull(4)) null else c.getDouble(4), if (c.isNull(5)) "" else c.getString(5), if (c.isNull(6)) null else c.getDouble(6))
                    }
                }.isSuccess
                if (ok) break
                workouts.clear()
            }
            daily to workouts
        }
    }

    /** Lit une sauvegarde déchiffrée (zip). La base passe par un fichier temporaire de [tmpDir], effacé ensuite. */
    fun read(zipBytes: ByteArray, tmpDir: File, db: Db = androidDb, zone: ZoneId = ZoneId.systemDefault()): Data {
        val files = HashMap<String, ByteArray>()
        try {
            ZipInputStream(ByteArrayInputStream(zipBytes)).use { z ->
                while (true) {
                    val e = z.nextEntry ?: break
                    if (e.name in setOf("info.json", "prefs.json", "monivie.db")) files[e.name] = z.readBytes()
                }
            }
        } catch (e: Exception) { throw Problem.Damaged(e.message ?: "zip") }
        val info = files["info.json"]?.let { runCatching { JSONObject(String(it)) }.getOrNull() } ?: throw Problem.Damaged("info.json")
        if (info.optLong("format", 1) > 1) throw Problem.Damaged("sauvegarde d'une version plus récente de Moni-vie : mets DomoTech à jour")
        val prefs = files["prefs.json"]?.let { runCatching { JSONObject(String(it)) }.getOrNull() }
        val order = prefs?.optJSONObject("source_order")?.optString("v")?.split(',')?.map { it.trim() }?.filter { it.isNotEmpty() }?.takeIf { it.isNotEmpty() } ?: DEFAULT_ORDER
        val bytes = files["monivie.db"] ?: throw Problem.Damaged("monivie.db")
        val tmp = File.createTempFile("entrepot-monivie-", ".db", tmpDir)
        val (dailyRows, workoutRows) = try {
            tmp.writeBytes(bytes)
            db.read(tmp)
        } catch (e: Problem) { throw e } catch (e: Exception) { throw Problem.Damaged(e.message ?: "base") } finally {
            tmp.delete(); File(tmp.path + "-journal").delete()
        }
        // (mesure, jour) → [(rang de la source, valeur)]
        val raw = LinkedHashMap<Pair<String, LocalDate>, MutableList<Pair<Int, Double>>>()
        for (r in dailyRows) {
            val day = runCatching { LocalDate.parse(r.day) }.getOrNull() ?: continue
            raw.getOrPut(r.metric to day) { ArrayList() } += rank(r.source, order) to r.value
        }
        val daily = HashMap<String, TreeMap<LocalDate, Double>>()
        for ((k, values) in raw) {
            // Source prioritaire ; plusieurs lignes du même groupe : la plus grande pour un cumul, sinon la moyenne
            val best = values.minOf { it.first }
            val group = values.filter { it.first == best }.map { it.second }
            val total = Metrics.byKey(k.first)?.kind == Metrics.Kind.TOTAL
            val v = if (total) group.fold(-Double.MAX_VALUE) { a, b -> maxOf(a, b) } else group.sum() / group.size
            daily.getOrPut(k.first) { TreeMap() }[k.second] = v
        }
        val workouts = mergeWorkouts(workoutRows, order).map { w ->
            Workout(w.sport, Instant.ofEpochMilli(w.start).atZone(zone), ((w.end - w.start) / 60_000.0).coerceAtLeast(0.0), w.distance?.let { it / 1000.0 }, w.kcal, w.ascent)
        }.sortedBy { it.start }
        return Data(daily, workouts, info.optString("app", ""), info.optString("edition") == "sport")
    }

    private fun rank(source: String, order: List<String>): Int = order.indexOfFirst { source == it || source.startsWith("$it:") }.let { if (it < 0) Int.MAX_VALUE else it }

    /**
     * Comme Moni-vie (`WorkoutMerge`) : deux séances qui se chevauchent à moitié au moins n'en font
     * qu'une, celle de la source prioritaire, complétée par l'autre (sortie GPS recopiée dans Health Connect…).
     */
    fun mergeWorkouts(list: List<WorkoutRow>, order: List<String>): List<WorkoutRow> {
        val kept = ArrayList<WorkoutRow>()
        for (w in list.sortedWith(compareBy<WorkoutRow> { rank(it.source, order) }.thenBy { it.start })) {
            val i = kept.indexOfFirst { k ->
                val s = maxOf(k.start, w.start); val e = minOf(k.end, w.end)
                val shortest = maxOf(minOf(k.end - k.start, w.end - w.start) / 60_000.0, 1.0)
                e > s && (e - s) / 60_000.0 / shortest >= 0.5
            }
            if (i < 0) { kept += w; continue }
            val k = kept[i]
            kept[i] = k.copy(sport = if (k.sport == "other") w.sport else k.sport, distance = k.distance ?: w.distance,
                kcal = k.kcal ?: w.kcal, ascent = k.ascent ?: w.ascent)
        }
        return kept
    }

    private fun sportLabel(s: String): String = when (s) {
        "running" -> "Course"
        "walking" -> "Marche"
        "cycling", "biking" -> "Vélo"
        "swimming" -> "Natation"
        "strength", "weightlifting" -> "Musculation"
        "hiking" -> "Randonnée"
        "yoga" -> "Yoga"
        "mtb" -> "VTT"
        "trail" -> "Trail"
        "roller" -> "Roller"
        "skateboard" -> "Skateboard"
        "kayak" -> "Kayak"
        "skiing" -> "Ski"
        else -> capitalize(s.replace('_', ' '))
    }

    private fun categoryColor(cat: String): Int = when (cat) {
        "Sommeil" -> Color.VIOLET
        "Cœur et circulation" -> Color.RED
        "Composition corporelle" -> Color.AQUA
        "Respiration et température" -> Color.YELLOW
        "Activité" -> Color.GREEN
        else -> Color.ORANGE
    }

    /** Moyenne des valeurs journalières de la période (en unité affichée). */
    private fun avg(series: TreeMap<LocalDate, Double>, m: Metrics.Metric, from: LocalDate, to: LocalDate): Double? {
        val v = series.subMap(from, true, to, true).values.map { m.display(it) }
        return if (v.isEmpty()) null else v.sum() / v.size
    }

    private fun withUnit(m: Metrics.Metric, v: Double): String {
        val n = num(v, m.decimals)
        return if (m.unit.isEmpty()) n else if (m.unit.startsWith("/")) n + m.unit else "$n ${m.unit}"
    }

    /** 7,25 h → « 7 h 15 » */
    fun hours(h: Double): String {
        val m = rround(h * 60).toLong()
        return if (m < 60) "$m min" else "${m / 60} h ${"%02d".format(m % 60)}"
    }

    /** `{:+.0}` de Rust : « +12 », « -3 », « +0 ». */
    private fun signed0(x: Double): String {
        val s = BigDecimal(abs(x)).setScale(0, RoundingMode.HALF_EVEN).toPlainString()
        return (if (x < 0 || (x == 0.0 && 1.0 / x < 0)) "-" else "+") + s
    }

    fun report(d: Data, period: Period, anchor: LocalDate, today: LocalDate): Report {
        val (from, chartTo) = period.range(anchor)
        val (pf, pt) = period.range(period.shift(anchor, -1))
        val to = minOf(chartTo, today)
        val present = Metrics.ALL.filter { m -> d.daily[m.key]?.subMap(from, true, to, true)?.isNotEmpty() == true }
        val workouts = d.workouts.filter { val day = it.start.toLocalDate(); !day.isBefore(from) && !day.isAfter(to) }
        if (present.isEmpty() && workouts.isEmpty()) return Report(listOf("Aucune mesure sur cette période."), emptyList(), emptyList(), emptyList())
        val recap = ArrayList<String>()
        val kpis = ArrayList<Kpi>()
        val charts = ArrayList<app.entrepot.data.Chart>()
        val sections = ArrayList<Section>()
        fun perDay(m: Metrics.Metric) = if (m.kind == Metrics.Kind.TOTAL && period != Period.DAY) " / jour" else ""
        // Moni-sport : les chiffres du sport en tête
        fun sportKpis() {
            val before = d.workouts.filter { val day = it.start.toLocalDate(); !day.isBefore(pf) && !day.isAfter(pt) }
            if (workouts.isEmpty() && before.isEmpty()) return
            fun add(k: Kpi) { if (kpis.size < 4) kpis += k }
            add(Kpi("Séances", workouts.size.toString(), "", change(workouts.size.toDouble(), before.size.toDouble()), 1))
            val km = workouts.sumOf { it.distanceKm ?: 0.0 }; val kmB = before.sumOf { it.distanceKm ?: 0.0 }
            if (km > 0 || kmB > 0) add(Kpi("Distance", num(km, 1), "km", change(km, kmB), 1))
            val up = workouts.sumOf { it.ascent ?: 0.0 }; val upB = before.sumOf { it.ascent ?: 0.0 }
            if (up >= 1 || upB >= 1) add(Kpi("Dénivelé", num(up, 0), "m", change(up, upB), 1))
            val h = workouts.sumOf { it.minutes } / 60; val hB = before.sumOf { it.minutes } / 60
            add(Kpi("Durée", hours(h), "", change(h, hB), 1))
        }
        if (d.sport) sportKpis()
        for (key in HIGHLIGHTS) {
            if (kpis.size >= 4) break
            val m = present.firstOrNull { it.key == key } ?: continue
            val s = d.daily.getValue(m.key)
            val now = avg(s, m, from, to)
            val before = avg(s, m, pf, pt)
            kpis += Kpi(m.short, now?.let { num(it, m.decimals) } ?: "–", m.unit + perDay(m), change(now, before), m.better)
            if (kpis.size == 4) break
        }

        val daysWithData = d.daily.values.flatMap { it.subMap(from, true, to, true).keys }.toHashSet().size
        if (period != Period.DAY) recap += "Des mesures sur $daysWithData jour${plural(daysWithData)}."
        for (key in listOf("steps", "sleep_total", "weight")) {
            val m = Metrics.byKey(key) ?: continue
            val s = d.daily[key] ?: continue
            val v = avg(s, m, from, to) ?: continue
            val ch = change(v, avg(s, m, pf, pt))?.takeIf { abs(it) >= 0.02 }
            val what = when (key) {
                "steps" -> "${num(v, 0)} pas${if (period == Period.DAY) "" else " par jour en moyenne"}"
                "sleep_total" -> "${hours(v)} de sommeil${if (period == Period.DAY) "" else " par nuit"}"
                else -> {
                    val inRange = s.subMap(from, true, to, true)
                    val first = inRange.firstEntry()?.let { m.display(it.value) }
                    val last = inRange.lastEntry()?.let { m.display(it.value) }
                    if (first != null && last != null && period != Period.DAY && abs(last - first) >= 0.05)
                        "Poids : de ${num(first, 1)} à ${num(last, 1)} kg (${if (last > first) "+" else "−"}${num(abs(last - first), 1)} kg)"
                    else "Poids : ${num(v, 1)} kg"
                }
            }
            recap += capitalize(what) + (if (key == "weight") "" else ch?.let { compared(it, period) } ?: "") + "."
        }
        if (workouts.isNotEmpty()) {
            val mins = workouts.sumOf { it.minutes }
            recap += "${workouts.size} séance${plural(workouts.size)} de sport, ${hours(mins / 60)} au total."
            val ascent = workouts.sumOf { it.ascent ?: 0.0 }
            if (ascent >= 1.0) recap += "${num(workouts.sumOf { it.distanceKm ?: 0.0 }, 1)} km parcourus, ${num(ascent, 0)} m de dénivelé positif."
        }

        val ordered = HIGHLIGHTS.mapNotNull { k -> present.firstOrNull { it.key == k } } + present.filter { it.key !in HIGHLIGHTS }
        if (period != Period.DAY) {
            for (m in ordered) {
                val s = d.daily.getValue(m.key)
                val trend = m.kind == Metrics.Kind.AVERAGE && m.category != "Sommeil"
                charts += series("${m.label}${if (m.unit.isEmpty()) "" else " (${m.unit})"}",
                    dayBars(period, from, chartTo, today, { day -> s[day]?.let { m.display(it) } }, m.unit, m.decimals),
                    if (trend) ChartKind.CURVE else ChartKind.BARS, categoryColor(m.category), m.unit, m.decimals)
            }
        }
        val phases = listOf("Profond" to "sleep_deep", "Paradoxal" to "sleep_rem", "Léger" to "sleep_light", "Éveillé" to "sleep_awake").mapNotNull { (label, key) ->
            val m = Metrics.byKey(key) ?: return@mapNotNull null
            val v = avg(d.daily[key] ?: return@mapNotNull null, m, from, to) ?: return@mapNotNull null
            label to if (m.unit == "min") v / 60.0 else v
        }
        if (phases.size >= 2) {
            val total = maxOf(phases.sumOf { it.second }, 1e-9)
            val c = parts("Phases de sommeil (moyenne par nuit)",
                phases.map { (l, h) -> Bar(l, h, "$l : ${hours(h)} (${whole(h / total * 100)} %)", null, h <= 0.0) }, ChartKind.PIE, "h", 1).copy(color = Color.VIOLET)
            charts.add(minOf(charts.size, 2), c)
        }

        for (cat in Metrics.CATEGORIES) {
            val rows = ordered.filter { it.category == cat }.mapNotNull { m ->
                val s = d.daily.getValue(m.key)
                val v = avg(s, m, from, to) ?: return@mapNotNull null
                val ch = change(v, avg(s, m, pf, pt))
                val note = ch?.takeIf { abs(it) >= 0.005 }?.let { c ->
                    val good = when (m.better) { 1 -> c > 0; -1 -> c < 0; else -> true }
                    "${signed0(c * 100)} % vs ${period.previousLabel()}" + if (m.better != 0) (if (good) " · mieux" else " · moins bien") else ""
                }
                row(m.label, withUnit(m, v) + perDay(m), note = note)
            }
            if (rows.isNotEmpty()) sections += section(cat, if (period == Period.DAY) null else "moyenne sur la période", categoryColor(cat), rows)
        }
        if (workouts.isNotEmpty()) {
            val bySport = TreeMap<String, DoubleArray>() // séances, minutes, km, kcal, D+
            for (w in workouts) {
                val e = bySport.getOrPut(sportLabel(w.sport)) { DoubleArray(5) }
                e[0] += 1.0; e[1] += w.minutes; e[2] += w.distanceKm ?: 0.0; e[3] += w.kcal ?: 0.0; e[4] += w.ascent ?: 0.0
            }
            val sports = bySport.entries.map { it.key to it.value }.sortedByDescending { it.second[1] }
            val max = maxOf(sports.firstOrNull()?.second?.get(1) ?: 1.0, 1.0)
            val rows = sports.map { (s, e) ->
                val n = e[0].toInt()
                row(s, hours(e[1] / 60), share = (e[1] / max).toFloat(), amount = e[1],
                    note = listOf("$n séance${plural(n)}", if (e[2] > 0) "${num(e[2], 1)} km" else "", if (e[4] >= 1) "D+ ${num(e[4], 0)} m" else "",
                        if (e[3] > 0) "${num(e[3], 0)} kcal" else "")
                        .filter { it.isNotEmpty() }.joinToString(" · "))
            }
            sections += section("Sport", "${workouts.size} séance${plural(workouts.size)}", Color.GREEN, rows, pie = rows.size >= 2)
        }
        return Report(recap, kpis, charts, sections)
    }
}
