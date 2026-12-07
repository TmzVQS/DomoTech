package app.entrepot.apps.data

import android.content.Context
import android.os.Build
import app.entrepot.BuildConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

/** Erreur à montrer telle quelle (déjà en français). */
class UserMessage(message: String) : IOException(message)

/**
 * Les applis Android d'un compte GitHub : ses dépôts Kotlin/Java qui publient un APK dans leur
 * dernière version. Sans compte, GitHub n'accepte que 60 demandes par heure, et chacune compte
 * (même une réponse « inchangé » à l'ETag) : les versions d'un dépôt ne sont donc relues que s'il
 * a reçu un envoi depuis la dernière lecture (voir [RepoCache]). Une vérification ordinaire coûte
 * ainsi une seule demande par compte suivi.
 */
class Catalog(private val context: Context) {

    val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .build()
    val userAgent = "Depot/${BuildConfig.VERSION_NAME} (+https://github.com/TmzVQS/Depot)"

    private val dir = File(context.filesDir, "github").apply { mkdirs() }
    private val saved = File(context.filesDir, "catalog.json")

    private val _apps = MutableStateFlow(load())
    /** Dernier catalogue connu (vide au tout premier lancement). */
    val apps: StateFlow<List<RemoteApp>> = _apps.asStateFlow()

    private fun load(): List<RemoteApp> = runCatching { CatalogJson.decode(saved.readText()) }.getOrDefault(emptyList())

    /** Résultat d'une vérification : les applis, et les comptes qui n'ont pas pu être lus. */
    data class Refresh(val apps: List<RemoteApp>, val problems: List<String>)

    /**
     * Relit GitHub pour chaque compte suivi. Un compte illisible n'empêche pas les autres : ses applis
     * déjà connues restent affichées et le problème est signalé. Exception seulement si aucun ne répond.
     */
    /**
     * [force] : vérification demandée à la main. Chaque appli est relue même si son dépôt n'a rien reçu
     * depuis (une version publiée tard, après l'envoi du code, restait sinon cachée jusqu'au lendemain) ;
     * les réponses inchangées ne coûtent presque rien grâce à l'ETag.
     */
    suspend fun refresh(owners: List<String>, force: Boolean = false): Refresh = withContext(Dispatchers.IO) {
        if (owners.isEmpty()) throw UserMessage("Aucun compte GitHub suivi : ajoute-en un dans les réglages.")
        val results = coroutineScope { owners.map { o -> async { o to runCatching { appsOf(o, force) } } }.awaitAll() }
        val failed = results.filter { it.second.isFailure }
        if (failed.size == results.size) throw failed.first().second.exceptionOrNull()!!
        val previous = _apps.value
        val list = results.flatMap { (o, r) ->
            r.getOrElse { previous.filter { it.repo.substringBefore('/').equals(o, ignoreCase = true) } }
        }.distinctBy { it.repo.lowercase() }.sortedBy { it.name.lowercase() }
        _apps.value = list
        runCatching {
            val tmp = File(saved.parentFile, saved.name + ".tmp")
            tmp.writeText(CatalogJson.encode(list))
            tmp.renameTo(saved)
        }
        Refresh(list, failed.map { (o, r) -> "$o : " + friendly(r.exceptionOrNull()!!) })
    }

    /** Retire tout de suite les applis d'un compte qu'on ne suit plus. */
    fun forget(owner: String) {
        val list = _apps.value.filterNot { it.repo.substringBefore('/').equals(owner, ignoreCase = true) }
        _apps.value = list
        runCatching { saved.writeText(CatalogJson.encode(list)) }
    }

    private suspend fun appsOf(owner: String, force: Boolean): List<RemoteApp> = coroutineScope {
        val repos = try {
            JSONArray(get("https://api.github.com/users/$owner/repos?per_page=100&type=owner&sort=pushed")
                ?: throw UserMessage("compte introuvable sur GitHub."))
        } catch (e: org.json.JSONException) { throw UserMessage("réponse de GitHub illisible.") }
        val candidates = (0 until repos.length()).map { repos.getJSONObject(it) }.filter { Releases.isAndroidCandidate(it) }
        val abis = Build.SUPPORTED_ABIS.toList()
        candidates.map { r ->
            async {
                val full = r.getString("full_name")
                val pushed = r.optString("pushed_at")
                // Dépôt inchangé depuis la dernière lecture : rien à redemander à GitHub
                val cache = File(dir, "repo-" + full.lowercase().hashCode().toUInt().toString(16) + ".json")
                if (!force) runCatching { JSONObject(cache.readText()) }.getOrNull()?.let { c ->
                    if (RepoCache.reusable(c.optString("pushed"), pushed, c.optLong("fetched"), System.currentTimeMillis()))
                        return@async if (c.isNull("app")) null else CatalogJson.decode("[" + c.getString("app") + "]").firstOrNull()
                }
                val rels = get("https://api.github.com/repos/$full/releases?per_page=30")?.let { JSONArray(it) } ?: return@async null
                val app = Releases.parseReleases(full, r.optString("name"), r.optString("description"), rels, abis) { tag -> packageOf(full, tag) }
                runCatching {
                    cache.writeText(JSONObject().put("pushed", pushed).put("fetched", System.currentTimeMillis())
                        .put("app", app?.let { CatalogJson.encode(listOf(it)).removePrefix("[").removeSuffix("]") } ?: JSONObject.NULL).toString())
                }
                app
            }
        }.awaitAll().filterNotNull()
    }

    /** Identifiant Android d'une version, lu une fois dans son code (app/build.gradle.kts) puis gardé. */
    private fun packageOf(repo: String, tag: String): String? {
        val key = File(dir, "pkg-" + (repo + "@" + tag).hashCode().toUInt().toString(16))
        if (key.exists()) return key.readText().ifBlank { null }
        var id: String? = null
        for (path in listOf("app/build.gradle.kts", "app/build.gradle", "android/app/build.gradle.kts", "android/app/build.gradle")) {
            val text = runCatching { raw("https://raw.githubusercontent.com/$repo/$tag/$path") }.getOrNull() ?: continue
            id = Releases.applicationId(text)
            if (id != null) break
        }
        // Gardé même s'il est introuvable : on ne relit pas le code à chaque vérification
        key.writeText(id.orEmpty())
        return id
    }

    private fun raw(url: String): String? =
        client.newCall(Request.Builder().url(url).header("User-Agent", userAgent).build()).execute().use { r ->
            if (r.isSuccessful) r.body.string() else null
        }

    /** Requête à l'API GitHub avec cache ETag. Renvoie null si la ressource n'existe pas (404). */
    private fun get(url: String): String? {
        val f = File(dir, "api-" + url.hashCode().toUInt().toString(16))
        val etag = File(f.path + ".etag")
        val req = Request.Builder().url(url).header("User-Agent", userAgent).header("Accept", "application/vnd.github+json")
            .apply { if (f.exists() && etag.exists()) header("If-None-Match", etag.readText()) }.build()
        client.newCall(req).execute().use { r ->
            when {
                r.code == 304 -> return f.readText()
                r.code == 404 -> return null
                r.code == 403 || r.code == 429 -> {
                    val reset = r.header("X-RateLimit-Reset")?.toLongOrNull()
                    if (r.header("X-RateLimit-Remaining") == "0" && reset != null) {
                        val min = ((reset * 1000 - System.currentTimeMillis()) / 60_000).coerceAtLeast(1)
                        throw UserMessage("GitHub limite le nombre de vérifications : réessaie dans $min min.")
                    }
                    throw UserMessage("GitHub refuse la demande pour l'instant (${r.code}). Réessaie plus tard.")
                }
                !r.isSuccessful -> throw UserMessage("GitHub ne répond pas correctement (${r.code}). Réessaie plus tard.")
            }
            val body = r.body.string()
            f.writeText(body)
            r.header("ETag")?.let { etag.writeText(it) } ?: etag.delete()
            return body
        }
    }
}

/** Message compréhensible pour une vérification ou un téléchargement qui échoue. */
fun friendly(t: Throwable): String = when (t) {
    is UserMessage -> t.message.orEmpty()
    is java.net.UnknownHostException, is java.net.ConnectException, is java.net.NoRouteToHostException ->
        "Pas d'accès à Internet. Vérifie ta connexion, ou l'autorisation « Réseau » de DomoTech dans les réglages d'Android."
    is java.net.SocketTimeoutException -> "La connexion est trop lente ou a été coupée. Réessaie un peu plus tard."
    is java.io.InterruptedIOException -> "Téléchargement interrompu."
    else -> t.message ?: t.javaClass.simpleName
}
