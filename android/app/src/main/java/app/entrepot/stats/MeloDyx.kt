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
    data class Listen(val at: ZonedDateTime, val title: String, val artist: String, val seconds: Double)
    data class Playlist(val name: String, val tracks: Int)
    data class Data(val listens: List<Listen>, val playlists: List<Playlist>)

    fun parse(text: String, zone: ZoneId = ZoneId.systemDefault()): Data {
        val v = JSONObject(text)
        require(v.optString("format") == "melodyx-backup") { "Ce fichier n'est pas une sauvegarde MeloDyx." }
        val listens = ArrayList<Listen>()
        v.optJSONArray("listens")?.let { a ->
            for (i in 0 until a.length()) {
                val l = a.optJSONArray(i) ?: continue
                if (l.length() < 3 || l.isNull(0)) continue
                val ms = (l.opt(0) as? Number)?.toLong() ?: continue
                val title = if (l.isNull(2)) "?" else (l.opt(2) as? String ?: "?")
                val artist = (l.opt(3) as? String)?.takeIf { it.isNotEmpty() } ?: "Artiste inconnu"
                val secs = (l.opt(4) as? Number)?.toDouble()?.takeIf { it > 0.0 } ?: 210.0
                listens += Listen(Instant.ofEpochMilli(ms).atZone(zone), title, artist, secs)
            }
        }
        val playlists = ArrayList<Playlist>()
        v.optJSONArray("playlists")?.let { a ->
            for (i in 0 until a.length()) {
                val p = a.optJSONObject(i) ?: continue
                if (p.optLong("deletedAt", 0) != 0L) continue
                playlists += Playlist(if (p.isNull("name")) "?" else p.optString("name", "?"), p.optJSONArray("entries")?.length() ?: 0)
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
        if (cur.isEmpty()) return Report(listOf("Aucune écoute sur cette période."), emptyList(), emptyList(), if (d.playlists.isNotEmpty()) listOf(playlists(d)) else emptyList())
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
            byHour[l.at.hour] += l.seconds / 60.0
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
        if (newArtists.isNotEmpty() && period != Period.DAY) {
            recap += "${newArtists.size} artiste${plural(newArtists.size)} découvert${plural(newArtists.size)} : ${newArtists.take(5).joinToString(", ")}."
        }

        if (period != Period.DAY) {
            val perDay = HashMap<LocalDate, Double>()
            for (l in d.listens) perDay[l.at.toLocalDate()] = (perDay[l.at.toLocalDate()] ?: 0.0) + l.seconds / 60.0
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
        if (d.playlists.isNotEmpty()) sections += playlists(d)
        return Report(recap, kpis, charts, sections)
    }

    private fun playlists(d: Data) = section("Playlists", "${d.playlists.size} au total", Color.AQUA,
        d.playlists.map { row(it.name, "${it.tracks} titre${plural(it.tracks)}") })
}
