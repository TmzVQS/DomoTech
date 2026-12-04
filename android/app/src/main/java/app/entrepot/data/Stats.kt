package app.entrepot.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * Statistiques calculées par l'ordinateur (`GET /v1/stats/{appli}`) : le même rapport que
 * dans sa fenêtre (récapitulatif, chiffres clés, graphiques, sections).
 */
enum class Period(val id: String, val label: String) {
    DAY("day", "Jour"), WEEK("week", "Semaine"), MONTH("month", "Mois"), YEAR("year", "Année");

    companion object {
        fun byId(id: String?) = entries.firstOrNull { it.id == id } ?: WEEK
    }
}

/** Façon de dessiner un graphique (l'utilisateur peut en changer). */
enum class ChartKind(val id: String, val label: String) {
    BARS("bars", "Barres"), LINE("line", "Ligne"), CURVE("curve", "Courbe"), AREA("area", "Aire"), PIE("pie", "Camembert");

    companion object {
        fun byId(id: String?) = entries.firstOrNull { it.id == id }
    }
}

data class Kpi(val label: String, val value: String, val unit: String, val delta: Double?, val better: Int)

data class Bar(val label: String, val value: Double, val tooltip: String, val date: String?, val empty: Boolean)

data class Chart(
    val title: String, val bars: List<Bar>, val goal: Double?, val kind: ChartKind, val kinds: List<ChartKind>,
    val color: Int, val unit: String, val decimals: Int, val average: Double?,
)

data class Row(val label: String, val value: String, val share: Float?, val note: String?, val amount: Double?)

data class Section(val title: String, val subtitle: String?, val rows: List<Row>, val color: Int, val pie: Boolean, val other: Double?)

data class Report(val recap: List<String>, val kpis: List<Kpi>, val charts: List<Chart>, val sections: List<Section>)

data class StatsPage(
    val source: String, val file: String, val period: Period, val date: String, val from: String, val to: String,
    val title: String, val previous: String, val today: String, val report: Report,
    /** Moment où l'ordinateur a répondu (copie gardée sur le téléphone). */
    val fetchedAt: Long,
)

object StatsJson {
    private fun JSONObject.str(k: String): String? = if (isNull(k)) null else optString(k)
    private fun JSONObject.dbl(k: String): Double? = if (isNull(k) || !has(k)) null else optDouble(k).takeIf { !it.isNaN() }
    private inline fun <T> JSONArray?.list(f: (JSONObject) -> T): List<T> = if (this == null) emptyList() else (0 until length()).map { f(getJSONObject(it)) }

    fun parse(text: String, fetchedAt: Long): StatsPage {
        val o = JSONObject(text)
        return StatsPage(
            o.optString("appli"), o.optString("fichier"), Period.byId(o.optString("periode")), o.optString("date"), o.optString("du"), o.optString("au"),
            o.optString("titre"), o.optString("precedent"), o.optString("aujourdhui"), report(o.getJSONObject("rapport")), fetchedAt,
        )
    }

    /** Un rapport seul (même forme que celui de l'ordinateur). */
    fun report(r: JSONObject): Report {
        val recap = r.optJSONArray("recap")?.let { a -> (0 until a.length()).map { a.getString(it) } }.orEmpty()
        val kpis = r.optJSONArray("kpis").list { Kpi(it.optString("label"), it.optString("value"), it.optString("unit"), it.dbl("delta"), it.optInt("better")) }
        val charts = r.optJSONArray("charts").list { c ->
            val kind = ChartKind.byId(c.optString("kind")) ?: ChartKind.BARS
            val kinds = c.optJSONArray("kinds")?.let { a -> (0 until a.length()).mapNotNull { ChartKind.byId(a.getString(it)) } }.orEmpty().ifEmpty { listOf(kind) }
            Chart(
                c.optString("title"),
                c.optJSONArray("bars").list { b -> Bar(b.optString("label"), b.optDouble("value", 0.0), b.optString("tooltip"), b.str("date"), b.optBoolean("empty")) },
                c.dbl("goal"), kind, kinds, c.optInt("color"), c.optString("unit"), c.optInt("decimals"), c.dbl("average"),
            )
        }
        val sections = r.optJSONArray("sections").list { s ->
            Section(
                s.optString("title"), s.str("subtitle"),
                s.optJSONArray("rows").list { w -> Row(w.optString("label"), w.optString("value"), w.dbl("share")?.toFloat(), w.str("note"), w.dbl("amount")) },
                s.optInt("color"), s.optBoolean("pie"), s.dbl("other"),
            )
        }
        return Report(recap, kpis, charts, sections)
    }
}

/** Dernières statistiques reçues, gardées sur le téléphone pour les revoir quand l'ordinateur dort. */
class StatsCache(context: Context) {
    private val dir = File(context.filesDir, "stats").apply { mkdirs() }

    private fun file(source: String, period: Period, date: String) = File(dir, "$source-${period.id}-$date.json")

    fun save(source: String, period: Period, date: String, text: String) {
        val f = file(source, period, date)
        f.writeText(text)
        f.setLastModified(System.currentTimeMillis())
        // On garde les 60 plus récentes
        dir.listFiles()?.sortedByDescending { it.lastModified() }?.drop(60)?.forEach { it.delete() }
    }

    fun load(source: String, period: Period, date: String): StatsPage? {
        val f = file(source, period, date).takeIf { it.exists() } ?: return null
        return runCatching { StatsJson.parse(f.readText(), f.lastModified()) }.getOrNull()
    }

    /** Copie la plus récente de cette appli et de cette période (quel que soit le jour). */
    fun latest(source: String, period: Period): StatsPage? =
        dir.listFiles { f -> f.name.startsWith("$source-${period.id}-") }?.maxByOrNull { it.lastModified() }
            ?.let { f -> runCatching { StatsJson.parse(f.readText(), f.lastModified()) }.getOrNull() }
}
