package app.entrepot.apps.data

import org.json.JSONArray
import org.json.JSONObject

/** Une appli publiée sur GitHub : sa dernière version et l'APK à installer. */
data class RemoteApp(
    val repo: String,          // « TmzVQS/Pellicule »
    val name: String,          // nom du dépôt, affiché tant que l'appli n'est pas installée
    val description: String,
    val packageName: String?,  // identifiant Android (null : inconnu, l'état installé ne peut pas être lu)
    val version: String,
    val notes: String,
    val apkUrl: String,
    val apkSize: Long,
    val published: Long,       // date de publication (ms)
    val page: String,          // page de la version sur GitHub
    /** Versions publiées (la plus récente d'abord) et leurs notes : pour dire ce qu'apporte la mise à jour. */
    val history: List<VersionNotes> = emptyList(),
) {
    /** Nouveautés depuis [installed] (toutes les versions plus récentes), ou les notes de la dernière si pas installée. */
    fun changesSince(installed: String?): List<VersionNotes> =
        if (installed == null) history.take(1).ifEmpty { listOf(VersionNotes(version, notes)) }
        else history.filter { Versions.compare(it.version, installed) > 0 }.ifEmpty {
            if (Versions.compare(version, installed) > 0) listOf(VersionNotes(version, notes)) else emptyList()
        }
}

data class VersionNotes(val version: String, val notes: String)

/** Ce que l'appli est sur ce téléphone par rapport à sa dernière version. */
enum class Status { NOT_INSTALLED, UPDATE, UP_TO_DATE, NEWER }

object Versions {
    /** Compare deux versions « x.y.z » (un « v » devant et un suffixe « -beta » sont ignorés). */
    fun compare(a: String, b: String): Int {
        fun parts(v: String) = v.trim().removePrefix("v").substringBefore('-').substringBefore('+').split(".").map { it.toIntOrNull() ?: 0 }
        val pa = parts(a); val pb = parts(b)
        for (i in 0 until maxOf(pa.size, pb.size)) {
            val d = pa.getOrElse(i) { 0 }.compareTo(pb.getOrElse(i) { 0 })
            if (d != 0) return d
        }
        return 0
    }

    fun status(installed: String?, latest: String): Status = when {
        installed == null -> Status.NOT_INSTALLED
        compare(latest, installed) > 0 -> Status.UPDATE
        compare(latest, installed) < 0 -> Status.NEWER
        else -> Status.UP_TO_DATE
    }
}

object Releases {
    data class Asset(val name: String, val url: String, val size: Long)

    /**
     * L'APK à installer parmi les fichiers d'une version : celui de l'architecture du téléphone
     * ([abis], par ordre de préférence) s'il y en a un par architecture, sinon l'APK unique.
     */
    fun pickApk(assets: List<Asset>, abis: List<String>): Asset? {
        val apks = assets.filter { it.name.endsWith(".apk", ignoreCase = true) }
        if (apks.isEmpty()) return null
        for (abi in abis) apks.firstOrNull { it.name.contains(abi) }?.let { return it }
        // APK par architecture, aucune pour ce téléphone : rien d'installable
        val known = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
        val universal = apks.filter { a -> known.none { a.name.contains(it) } }
        return universal.firstOrNull()
    }

    /** Identifiant Android lu dans app/build.gradle(.kts) : `applicationId = "x"` ou `applicationId "x"`. */
    fun applicationId(gradle: String): String? =
        Regex("""applicationId\s*=?\s*["']([A-Za-z0-9_.]+)["']""").find(gradle)?.groupValues?.get(1)

    /** Dépôts susceptibles d'être des applis Android (les autres ne sont pas interrogés). */
    fun isAndroidCandidate(repo: JSONObject): Boolean =
        !repo.optBoolean("fork") && !repo.optBoolean("archived") &&
            (repo.optString("language") in setOf("Kotlin", "Java", "Dart") ||
                // Dépôt à plusieurs langages (appli Android + appli d'ordinateur en Rust…) : étiquette « android »
                repo.optJSONArray("topics")?.let { t -> (0 until t.length()).any { t.optString(it) == "android" } } == true)

    /** Lit la réponse « dernière version » de GitHub. */
    fun parseRelease(repo: String, name: String, description: String, json: JSONObject, abis: List<String>, packageName: String?): RemoteApp? {
        val arr = json.optJSONArray("assets") ?: JSONArray()
        val assets = (0 until arr.length()).map { arr.getJSONObject(it) }.map {
            Asset(it.optString("name"), it.optString("browser_download_url"), it.optLong("size"))
        }
        val apk = pickApk(assets, abis) ?: return null
        return RemoteApp(
            repo = repo, name = name, description = description, packageName = packageName,
            version = json.optString("tag_name").removePrefix("v"),
            notes = cleanNotes(json.optString("body")),
            apkUrl = apk.url, apkSize = apk.size,
            published = runCatching { java.time.Instant.parse(json.optString("published_at")).toEpochMilli() }.getOrDefault(0L),
            page = json.optString("html_url"),
        )
    }

    /**
     * Liste des versions d'un dépôt (réponse « releases » de GitHub) : la plus récente publiée
     * (ni brouillon ni préversion) qui a un APK installable, avec l'historique des notes.
     */
    fun parseReleases(repo: String, name: String, description: String, arr: JSONArray, abis: List<String>, packageOf: (String) -> String?): RemoteApp? {
        val published = (0 until arr.length()).map { arr.getJSONObject(it) }
            .filter { !it.optBoolean("draft") && !it.optBoolean("prerelease") && it.optString("tag_name").isNotBlank() }
            .sortedWith { a, b -> Versions.compare(b.optString("tag_name"), a.optString("tag_name")) }
        val latest = published.firstOrNull { r ->
            val assets = r.optJSONArray("assets") ?: JSONArray()
            pickApk((0 until assets.length()).map { assets.getJSONObject(it) }.map { Asset(it.optString("name"), "", 0) }, abis) != null
        } ?: return null
        val history = published.map { VersionNotes(it.optString("tag_name").removePrefix("v"), cleanNotes(it.optString("body"))) }
        return parseRelease(repo, name, description, latest, abis, packageOf(latest.optString("tag_name")))?.copy(history = history)
    }

    /** Notes de version lisibles sans Markdown : puces « • », titres et gras retirés. */
    fun cleanNotes(md: String): String = md.replace("\r", "").lines().joinToString("\n") { l ->
        var t = l.trimEnd()
        t = t.replace(Regex("""^#{1,6}\s*"""), "")
        t = t.replace(Regex("""^(\s*)[-*+]\s+"""), "$1• ")
        t = t.replace("**", "").replace("__", "").replace("`", "")
        t = t.replace(Regex("""\[([^\]]+)]\(([^)]+)\)"""), "$1")
        t
    }.replace(Regex("\n{3,}"), "\n\n").trim()
}

/** Quand relire les versions d'un dépôt (chaque lecture compte dans la limite de GitHub). */
object RepoCache {
    /**
     * Délai pendant lequel une version peut encore arriver après un envoi : le script pousse, puis envoie
     * l'APK (plus de 200 Mo pour Pellicule, long sur une connexion lente) et seulement alors publie la version.
     */
    const val SETTLE_MS = 60 * 60_000L
    /** Relecture de sécurité même sans envoi (version modifiée à la main sur GitHub). */
    const val MAX_AGE_MS = 24 * 3600_000L

    /**
     * La lecture gardée vaut encore si le dépôt n'a rien reçu depuis ([pushedNow] identique), si elle a été
     * faite assez longtemps après cet envoi pour inclure sa version, et si elle a moins d'un jour.
     */
    fun reusable(pushedThen: String, pushedNow: String, fetched: Long, now: Long): Boolean {
        if (pushedNow.isBlank() || pushedThen != pushedNow || fetched <= 0) return false
        val pushedAt = runCatching { java.time.Instant.parse(pushedNow).toEpochMilli() }.getOrNull() ?: return false
        return fetched >= pushedAt + SETTLE_MS && now - fetched in 0 until MAX_AGE_MS
    }
}

/** Catalogue enregistré (affiché tout de suite à l'ouverture, même sans réseau). */
object CatalogJson {
    fun encode(list: List<RemoteApp>): String = JSONArray().apply {
        list.forEach { a ->
            put(JSONObject().put("repo", a.repo).put("name", a.name).put("description", a.description)
                .put("package", a.packageName ?: JSONObject.NULL).put("version", a.version).put("notes", a.notes)
                .put("apk", a.apkUrl).put("size", a.apkSize).put("published", a.published).put("page", a.page)
                .put("history", JSONArray().apply { a.history.forEach { h -> put(JSONObject().put("v", h.version).put("n", h.notes)) } }))
        }
    }.toString()

    fun decode(s: String): List<RemoteApp> {
        val arr = JSONArray(s)
        return (0 until arr.length()).mapNotNull { i ->
            val o = arr.optJSONObject(i) ?: return@mapNotNull null
            RemoteApp(o.optString("repo"), o.optString("name"), o.optString("description"),
                if (o.isNull("package")) null else o.optString("package").ifBlank { null },
                o.optString("version"), o.optString("notes"), o.optString("apk"), o.optLong("size"), o.optLong("published"), o.optString("page"),
                (o.optJSONArray("history") ?: JSONArray()).let { h -> (0 until h.length()).map { VersionNotes(h.getJSONObject(it).optString("v"), h.getJSONObject(it).optString("n")) } })
        }
    }
}

object Accounts {
    /** Nom de compte GitHub tapé ou collé (« @nom », lien du profil…) → « nom », ou null s'il n'est pas valide. */
    fun normalize(input: String): String? {
        val t = input.trim().removePrefix("@").replace(Regex("""^(https?://)?(www\.)?github\.com/""", RegexOption.IGNORE_CASE), "")
            .substringBefore('/').trim()
        return t.takeIf { Regex("""^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$""").matches(it) }
    }

    /** Ajoute un compte (sans doublon, majuscules ignorées). */
    fun add(list: List<String>, name: String): List<String> = if (list.any { it.equals(name, true) }) list else list + name

    fun encode(list: List<String>): String = JSONArray(list).toString()
    fun decode(s: String): List<String> = JSONArray(s).let { a -> (0 until a.length()).map { a.getString(it) } }
}

fun formatBytes(b: Long): String = when {
    b <= 0 -> "—"
    b < 1_000_000 -> "%d Ko".format(java.util.Locale.FRANCE, (b + 999) / 1000)
    b < 1_000_000_000 -> "%.0f Mo".format(java.util.Locale.FRANCE, b / 1e6)
    else -> "%.1f Go".format(java.util.Locale.FRANCE, b / 1e9)
}
