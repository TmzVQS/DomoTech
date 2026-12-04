package app.entrepot.stats

import app.entrepot.data.Bar
import app.entrepot.data.ChartKind
import app.entrepot.data.Kpi
import app.entrepot.data.Period
import app.entrepot.data.Report
import app.entrepot.data.Section
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import kotlin.math.abs

/** Statistiques d'écoute MeloDyx, lues dans une sauvegarde `melodyx-backup` (port de bureau/src/stats/melodyx.rs). */
object MeloDyx {
    /** [exact] : date du journal ; sinon écoute reconstituée depuis l'historique par titre. */
    data class Listen(val at: ZonedDateTime, val title: String, val artist: String, val seconds: Double, val exact: Boolean = true)
    data class Playlist(val name: String, val tracks: Int, val seconds: Double, val titles: List<String>, val artists: List<String>)
    data class Data(val listens: List<Listen>, val playlists: List<Playlist>)

    // Mêmes règles que le récap de MeloDyx (data/Recap.kt)
    const val MAX_SECONDS = 20.0 * 60
    const val DEFAULT_SECONDS = 3.0 * 60
    private const val DUPLICATE_GAP_MS = 10_000L

    private fun listenSeconds(d: Double) = minOf(if (d > 0) d else DEFAULT_SECONDS, MAX_SECONDS)
    private fun artistOrUnknown(a: String) = a.ifEmpty { "Artiste inconnu" }

    fun parse(text: String, zone: ZoneId = ZoneId.systemDefault()): Data {
        val v = JSONObject(text)
        require(v.optString("format") == "melodyx-backup") { "Ce fichier n'est pas une sauvegarde MeloDyx." }
        fun at(ms: Long) = Instant.ofEpochMilli(ms).atZone(zone)
        // Journal daté : [date (ms), identifiant, titre, artiste, durée (s)]
        data class Raw(val ms: Long, val id: String, val title: String, val artist: String, val dur: Double)
        val raw = ArrayList<Raw>()
        v.optJSONArray("listens")?.let { a ->
            for (i in 0 until a.length()) {
                val l = a.optJSONArray(i) ?: continue
                if (l.length() < 3 || l.isNull(0)) continue
                val ms = (l.opt(0) as? Number)?.toLong() ?: continue
                raw += Raw(ms, l.opt(1) as? String ?: "", if (l.isNull(2)) "?" else (l.opt(2) as? String ?: "?"), l.opt(3) as? String ?: "",
                    (l.opt(4) as? Number)?.toDouble() ?: 0.0)
            }
        }
        val listens = ArrayList<Listen>()
        val lastAt = HashMap<String, Long>()
        val rawById = HashMap<String, MutableList<Long>>()
        for (r in raw.sortedBy { it.ms }) {
            val dup = lastAt[r.id]?.let { r.ms - it <= DUPLICATE_GAP_MS } == true
            lastAt[r.id] = r.ms
            rawById.getOrPut(r.id) { ArrayList() } += r.ms
            if (!dup) listens += Listen(at(r.ms), r.title, artistOrUnknown(r.artist), listenSeconds(r.dur), true)
        }
        // Historique par titre (avant le journal) : les écoutes manquantes sont réparties régulièrement
        v.optJSONArray("history")?.let { a ->
            for (i in 0 until a.length()) {
                val h = a.optJSONObject(i) ?: continue
                val id = h.optString("id").ifEmpty { continue }
                val n = maxOf(h.optLong("n", 1), 1)
                val first = h.optLong("first", 0)
                val last = h.optLong("last", 0)
                val logged = rawById[id].orEmpty()
                val old = n - logged.size
                if (old <= 0 || first <= 0) continue
                val end = maxOf(logged.minOrNull()?.minus(1) ?: last, first)
                val title = if (h.isNull("title")) "?" else h.optString("title", "?")
                val artist = artistOrUnknown(h.optString("artist", ""))
                val seconds = listenSeconds(h.optDouble("dur", 0.0).takeIf { !it.isNaN() } ?: 0.0)
                for (k in 0 until old) {
                    val ms = if (old == 1L) first else first + (end - first) * k / (old - 1)
                    listens += Listen(at(ms), title, artist, seconds, k == 0L || (k == old - 1 && logged.isEmpty()))
                }
            }
        }
        val playlists = ArrayList<Playlist>()
        v.optJSONArray("playlists")?.let { a ->
            for (i in 0 until a.length()) {
                val p = a.optJSONObject(i) ?: continue
                if (p.optLong("deletedAt", 0) != 0L) continue
                val e = p.optJSONArray("entries")
                val entries = (0 until (e?.length() ?: 0)).mapNotNull { e!!.optJSONObject(it) }
                playlists += Playlist(if (p.isNull("name")) "?" else p.optString("name", "?"), e?.length() ?: 0,
                    entries.sumOf { listenSeconds(it.optDouble("dur", 0.0).takeIf { d -> !d.isNaN() } ?: 0.0) },
                    entries.map { if (it.isNull("title")) "?" else it.optString("title", "?") },
                    entries.map { artistOrUnknown(it.optString("artist", "")) })
            }
        }
        return Data(listens.sortedBy { it.at.toInstant() }, playlists)
    }

    /** « 3 h 20 », « 45 min » */
    fun duration(seconds: Double): String {
        val m = rround(seconds / 60).toLong()
        return if (m >= 60) "${m / 60} h ${"%02d".format(m % 60)}" else "$m min"
    }

    private fun inRange(d: Data, from: LocalDate, to: LocalDate) = d.listens.filter { val day = it.at.toLocalDate(); !day.isBefore(from) && !day.isAfter(to) }

    fun report(d: Data, period: Period, anchor: LocalDate, today: LocalDate): Report {
        val (from, to) = period.range(anchor)
        val (pf, pt) = period.range(period.shift(anchor, -1))
        val cur = inRange(d, from, to)
        val prev = inRange(d, pf, pt)
        if (cur.isEmpty()) return Report(listOf("Aucune écoute sur cette période."), emptyList(), emptyList(), playlists(d))
        val recap = ArrayList<String>()
        val kpis = ArrayList<Kpi>()
        val charts = ArrayList<app.entrepot.data.Chart>()
        val sections = ArrayList<Section>()
        val secs = cur.sumOf { it.seconds }
        val prevSecs = prev.sumOf { it.seconds }
        val artists = cur.map { it.artist }.toHashSet()
        val titles = cur.map { it.title to it.artist }.toHashSet()
        kpis += Kpi("Temps d'écoute", duration(secs), "", change(secs, prevSecs.takeIf { it > 0 }), 0)
        kpis += Kpi("Écoutes", num(cur.size.toDouble(), 0), "", change(cur.size.toDouble(), prev.size.toDouble().takeIf { it > 0 }), 0)
        kpis += Kpi("Artistes", artists.size.toString(), "", null, 0)
        kpis += Kpi("Titres", titles.size.toString(), "", null, 0)

        val seenArtists = d.listens.filter { it.at.toLocalDate().isBefore(from) }.map { it.artist }.toHashSet()
        val newArtists = ArrayList<String>()
        for (l in cur) if (l.artist !in seenArtists && l.artist !in newArtists) newArtists += l.artist

        val byArtist = LinkedHashMap<String, Pair<Int, Double>>()
        val byTitle = LinkedHashMap<Pair<String, String>, Int>()
        val byHour = DoubleArray(24)
        for (l in cur) {
            val a = byArtist[l.artist] ?: (0 to 0.0)
            byArtist[l.artist] = (a.first + 1) to (a.second + l.seconds)
            byTitle[l.title to l.artist] = (byTitle[l.title to l.artist] ?: 0) + 1
            // Heures : dates exactes seulement (comme le récap de MeloDyx)
            if (l.exact) byHour[l.at.hour] += l.seconds / 60.0
        }
        val artistsSorted = byArtist.entries.map { it.key to it.value }
            .sortedWith(compareByDescending<Pair<String, Pair<Int, Double>>> { it.second.second }.thenBy { it.first })
        val titlesSorted = byTitle.entries.map { it.key to it.value }
            .sortedWith(compareByDescending<Pair<Pair<String, String>, Int>> { it.second }.thenBy { it.first.first }.thenBy { it.first.second })

        val ch = change(secs, prevSecs.takeIf { it > 0 })?.takeIf { abs(it) >= 0.05 }
        recap += "${duration(secs)} d'écoute${if (period == Period.DAY) "" else ", ${num(cur.size.toDouble(), 0)} écoutes"}" +
            (ch?.let { ", ${whole(abs(it) * 100)} % de ${if (it > 0) "plus" else "moins"} que ${period.previousLabel()}" } ?: "") + "."
        artistsSorted.firstOrNull()?.let { (a, ns) -> recap += "Artiste le plus écouté : $a (${ns.first} écoute${plural(ns.first)}, ${duration(ns.second)})." }
        titlesSorted.firstOrNull()?.let { (ta, n) -> recap += "Titre le plus écouté : ${ta.first} de ${ta.second} ($n fois)." }
        // Heure la plus écoutée ; en cas d'égalité la dernière, comme `max_by` en Rust
        var peak = 0
        for (h in 0 until 24) if (byHour[h] >= byHour[peak]) peak = h
        recap += "Tu écoutes surtout vers $peak h."
        if (cur.any { !it.exact }) recap += "Une partie de ces écoutes date d'avant le journal détaillé de MeloDyx : leurs dates sont estimées."
        if (newArtists.isNotEmpty() && period != Period.DAY) {
            recap += "${newArtists.size} artiste${plural(newArtists.size)} découvert${plural(newArtists.size)} : ${newArtists.take(5).joinToString(", ")}."
        }

        if (period != Period.DAY) {
            val perDay = HashMap<LocalDate, Double>()
            // Jour par jour : dates exactes seulement ; mois par mois (année) : avec les écoutes estimées, comme MeloDyx
            for (l in d.listens) if (l.exact || period == Period.YEAR) perDay[l.at.toLocalDate()] = (perDay[l.at.toLocalDate()] ?: 0.0) + l.seconds / 60.0
            charts += series(if (period == Period.YEAR) "Minutes d'écoute : moyenne par jour, mois par mois" else "Minutes d'écoute par jour",
                dayBars(period, from, to, today, { perDay[it] }, "min", 0), ChartKind.BARS, Color.MAGENTA, "min", 0)
        }
        charts += series("Heures d'écoute dans la journée",
            (0 until 24).map { h -> Bar(if (h % 3 == 0) "$h h" else "", byHour[h], "$h h – ${h + 1} h : ${duration(byHour[h] * 60)}", null, false) },
            ChartKind.AREA, Color.VIOLET, "min", 0).copy(average = null)

        val amax = maxOf(artistsSorted.firstOrNull()?.second?.second ?: 1.0, 1.0)
        val top = artistsSorted.take(10).sumOf { it.second.second }
        sections += section("Artistes les plus écoutés", null, Color.MAGENTA, artistsSorted.take(10).map { (a, ns) ->
            row(a, duration(ns.second), share = (ns.second / amax).toFloat(), note = "${ns.first} écoute${plural(ns.first)}", amount = ns.second)
        }, pie = true, other = secs - top)
        val tmax = (titlesSorted.firstOrNull()?.second ?: 1).toFloat()
        sections += section("Titres les plus écoutés", null, Color.BLUE, titlesSorted.take(10).map { (ta, n) -> row("${ta.first} · ${ta.second}", "$n fois", share = n.toFloat() / tmax) })
        if (newArtists.isNotEmpty()) {
            sections += section("Découvertes", "artistes écoutés pour la première fois", Color.GREEN, newArtists.take(12).map { row(it, "") })
        }
        sections += playlists(d)
        return Report(recap, kpis, charts, sections)
    }

    /** Les playlists (les plus fournies d'abord, en camembert) et les artistes qui y reviennent le plus. */
    private fun playlists(d: Data): List<Section> {
        if (d.playlists.isEmpty()) return emptyList()
        val list = d.playlists.sortedWith(compareByDescending<Playlist> { it.tracks }.thenBy { it.name })
        val total = list.sumOf { it.tracks }
        val max = maxOf(list.first().tracks, 1).toFloat()
        val shown = list.take(12)
        val rest = list.drop(12).sumOf { it.tracks }
        val rows = shown.map { p ->
            row(p.name, "${p.tracks} titre${plural(p.tracks)}" + if (p.tracks > 0) " · ${duration(p.seconds)}" else "",
                share = p.tracks / max, amount = p.tracks.toDouble(),
                note = if (p.titles.isEmpty()) null else p.titles.take(3).joinToString(", ") + if (p.titles.size > 3) ", …" else "")
        }
        val pie = rows.size >= 2 && total > 0
        val out = arrayListOf(section("Playlists", "${list.size} playlist${plural(list.size)}, $total titres au total", Color.AQUA, rows, pie = pie, other = if (pie) rest.toDouble() else 0.0))
        val byArtist = HashMap<String, Int>()
        for (p in d.playlists) for (a in p.artists) byArtist[a] = (byArtist[a] ?: 0) + 1
        val artists = byArtist.entries.map { it.key to it.value }.sortedWith(compareByDescending<Pair<String, Int>> { it.second }.thenBy { it.first })
        if (artists.size >= 2) {
            val top = artists.first().second.toFloat()
            out += section("Artistes les plus présents dans tes playlists", null, Color.YELLOW,
                artists.take(8).map { (a, n) -> row(a, "$n titre${plural(n)}", share = n / top) })
        }
        return out
    }
}
