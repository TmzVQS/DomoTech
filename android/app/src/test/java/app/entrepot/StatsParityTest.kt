package app.entrepot

import app.entrepot.data.Period
import app.entrepot.data.Report
import app.entrepot.data.StatsJson
import app.entrepot.stats.MeloDyx
import app.entrepot.stats.MoniVie
import app.entrepot.stats.NutriFood
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.sql.DriverManager
import java.time.LocalDate
import java.time.ZoneId
import kotlin.math.abs

/**
 * Le téléphone calcule les statistiques comme l'ordinateur : chaque rapport est comparé à celui
 * produit par le code Rust (bureau, `ENTREPOT_REFERENCE=1 TZ=Europe/Paris cargo test reference_reports`).
 */
class StatsParityTest {
    private val data = File("../../bureau/tests/testdata")
    private val refs = File(javaClass.classLoader!!.getResource("reference")!!.toURI())
    private val zone = ZoneId.of("Europe/Paris")
    private val today = LocalDate.of(2026, 12, 3)

    private val jdbc = MoniVie.Db { file ->
        DriverManager.getConnection("jdbc:sqlite:${file.path}").use { c ->
            val daily = ArrayList<MoniVie.DailyRow>()
            c.createStatement().executeQuery("SELECT metric, day, source, value FROM daily").use { r ->
                while (r.next()) daily += MoniVie.DailyRow(r.getString(1), r.getString(2), r.getString(3), r.getDouble(4))
            }
            val workouts = ArrayList<MoniVie.WorkoutRow>()
            c.createStatement().executeQuery("SELECT sport, start, end_time, distance, kcal, source FROM workouts ORDER BY start").use { r ->
                while (r.next()) {
                    val dist = r.getDouble(4).takeUnless { r.wasNull() }
                    val kcal = r.getDouble(5).takeUnless { r.wasNull() }
                    workouts += MoniVie.WorkoutRow(r.getString(1), r.getLong(2), r.getLong(3), dist, kcal, r.getString(6) ?: "")
                }
            }
            daily to workouts
        }
    }

    @Test fun sameReportsAsTheComputer() {
        val tmp = File(System.getProperty("java.io.tmpdir"))
        val nutri = NutriFood.parse(File(data, "Nutrifood-2026-12-03.json").readText())
        val melo = MeloDyx.parse(File(data, "MeloDyx-auto-2026-12-01.json").readText(), zone)
        val zip = MoniVie.decrypt(File(data, "Moni-vie-2026-12-03_08h30.monivie").readBytes(), "motdepasse-test")
        val moni = MoniVie.read(zip, tmp, jdbc, zone)
        val files = refs.listFiles()!!.sortedBy { it.name }
        assertEquals(54, files.size)
        // Journées incomplètes : objectif relevé comme dans le test Rust
        val nutriHigh = nutri.copy(goals = nutri.goals.copy(kcal = 3000.0))
        for (f in files) {
            val (app, period, date) = Regex("""^(\w+)-(\w+)-(\d{4}-\d\d-\d\d)\.json$""").find(f.name)!!.destructured
            val p = Period.byId(period)
            val d = LocalDate.parse(date)
            val mine = when (app) {
                "nutrifood" -> NutriFood.report(nutri, p, d, today)
                "nutrifood_partiel" -> NutriFood.report(nutriHigh, p, d, today, keepPartial = false)
                "nutrifood_garde" -> NutriFood.report(nutriHigh, p, d, today, keepPartial = true)
                "melodyx" -> MeloDyx.report(melo, p, d, today)
                else -> MoniVie.report(moni, p, d, today)
            }
            same(StatsJson.report(JSONObject(f.readText())), mine, f.name)
        }
    }

    @Test fun sameWorkoutFromTwoSourcesCountsOnce() {
        val order = listOf("manuel", "gps", "fichier", "withings", "hc")
        fun w(source: String, start: Long, end: Long, d: Double?, up: Double?) = MoniVie.WorkoutRow("running", start, end, d, null, source, up)
        val m = MoniVie.mergeWorkouts(listOf(w("hc", 1_000, 3_600_000, 5_100.0, null), w("gps", 0, 3_600_000, 5_000.0, 80.0), w("hc", 40_000_000, 43_600_000, null, null)), order)
        assertEquals(2, m.size)
        assertEquals("gps", m[0].source)
        assertEquals(80.0, m[0].ascent!!, 0.0)
    }

    @Test fun wrongPassword() {
        val bytes = File(data, "Moni-vie-2026-12-03_08h30.monivie").readBytes()
        assertTrue(runCatching { MoniVie.decrypt(bytes, "mauvais") }.exceptionOrNull() is MoniVie.Problem.WrongPassword)
        assertTrue(runCatching { MoniVie.decrypt(ByteArray(80), "x") }.exceptionOrNull() is MoniVie.Problem.NotMonivie)
    }

    private fun close(a: Double?, b: Double?, what: String) {
        if (a == null || b == null) { assertEquals(what, a, b); return }
        assertTrue("$what : $a ≠ $b", abs(a - b) <= 1e-6 * maxOf(1.0, abs(a)))
    }

    private fun same(ref: Report, mine: Report, where: String) {
        assertEquals("$where récapitulatif", ref.recap, mine.recap)
        assertEquals("$where nombre de chiffres clés", ref.kpis.size, mine.kpis.size)
        ref.kpis.zip(mine.kpis).forEach { (a, b) ->
            assertEquals("$where kpi", a.copy(delta = null), b.copy(delta = null)); close(a.delta, b.delta, "$where ${a.label}")
        }
        assertEquals("$where graphiques", ref.charts.map { it.title }, mine.charts.map { it.title })
        ref.charts.zip(mine.charts).forEach { (a, b) ->
            val w = "$where / ${a.title}"
            assertEquals(w, listOf(a.kind, a.kinds, a.color, a.unit, a.decimals), listOf(b.kind, b.kinds, b.color, b.unit, b.decimals))
            close(a.goal, b.goal, "$w objectif"); close(a.average, b.average, "$w moyenne")
            assertEquals("$w barres", a.bars.size, b.bars.size)
            a.bars.zip(b.bars).forEach { (x, y) ->
                assertEquals(w, listOf(x.label, x.tooltip, x.date, x.empty), listOf(y.label, y.tooltip, y.date, y.empty)); close(x.value, y.value, "$w ${x.label}")
            }
        }
        assertEquals("$where sections", ref.sections.map { it.title }, mine.sections.map { it.title })
        ref.sections.zip(mine.sections).forEach { (a, b) ->
            val w = "$where / ${a.title}"
            assertEquals(w, listOf(a.subtitle, a.color, a.pie), listOf(b.subtitle, b.color, b.pie)); close(a.other, b.other, "$w autres")
            assertEquals("$w lignes", a.rows.map { listOf(it.label, it.value, it.note) }, b.rows.map { listOf(it.label, it.value, it.note) })
            a.rows.zip(b.rows).forEach { (x, y) -> close(x.share?.toDouble(), y.share?.toDouble(), "$w ${x.label} part"); close(x.amount, y.amount, "$w ${x.label}") }
        }
    }
}
