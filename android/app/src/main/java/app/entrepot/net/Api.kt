package app.entrepot.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import app.entrepot.data.Computer
import app.entrepot.data.Errors
import app.entrepot.data.Remote
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okio.BufferedSink
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.io.InputStream
import java.net.Inet4Address
import java.net.InetAddress
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager
import kotlin.coroutines.resume

/** Erreur renvoyée par l'ordinateur (code HTTP), avec un message en clair. */
class ServerError(val code: Int, message: String) : IOException(message)

object Pinning {
    fun sha256Hex(bytes: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    /**
     * N'accepte que le certificat de l'ordinateur jumelé (son empreinte vient du QR code). Un autre
     * appareil du Wi-Fi qui se ferait passer pour lui est refusé.
     */
    // Volontaire : le certificat de l'ordinateur est auto-signé, on l'accepte seulement si son
    // empreinte est exactement celle du QR code (épinglage), sinon tout est refusé.
    @android.annotation.SuppressLint("CustomX509TrustManager")
    class TrustOnly(private val fingerprint: String) : X509TrustManager {
        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = throw CertificateException("non utilisé")
        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            val cert = chain?.firstOrNull() ?: throw CertificateException("Pas de certificat")
            if (!sha256Hex(cert.encoded).equals(fingerprint, ignoreCase = true)) throw CertificateException("Ce n'est pas l'ordinateur jumelé")
        }
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    fun client(fingerprint: String, readTimeoutS: Long = 60): OkHttpClient {
        val tm = TrustOnly(fingerprint)
        val ssl = SSLContext.getInstance("TLS").apply { init(null, arrayOf(tm), null) }
        return OkHttpClient.Builder()
            .sslSocketFactory(ssl.socketFactory, tm)
            // Le certificat est épinglé : le nom d'hôte n'apporte rien de plus (et l'IP change)
            .hostnameVerifier { _, _ -> true }
            .connectTimeout(4, TimeUnit.SECONDS)
            .readTimeout(readTimeoutS, TimeUnit.SECONDS)
            .writeTimeout(readTimeoutS, TimeUnit.SECONDS)
            .build()
    }
}

/** Ce que l'ordinateur dit de lui (`GET /v1/etat`). */
data class Status(val name: String, val version: String?, val freeBytes: Long?, val wake: String? = null)

/** Adresses de l'ordinateur sur lesquelles on peut vraiment se connecter. */
object Addresses {
    /**
     * Sans les adresses IPv6 locales (« fe80::1%wlan0 ») : OkHttp les refuse, et l'ordinateur n'écoute qu'en IPv4.
     * Le Mac annonçait sa propre boucle « fe80::1 », ce qui faisait planter Photos (1.1.0 et avant).
     */
    fun usable(hosts: List<String?>): List<String> = hosts.filterNotNull().filter { it.isNotBlank() && !it.contains('%') && !it.startsWith("fe80:", ignoreCase = true) }.distinct()

    /** Parmi les adresses annoncées : IPv4 seulement, d'abord celle du même réseau que le téléphone. */
    fun pick(all: List<InetAddress>, sameNetwork: (InetAddress) -> Boolean): String? {
        val v4 = all.filter { it is Inet4Address && !it.isLoopbackAddress && !it.isLinkLocalAddress }
        return (v4.firstOrNull(sameNetwork) ?: v4.firstOrNull())?.hostAddress
    }
}

class Api(private val computer: Computer, private val knownPort: () -> Int? = { null }, private val knownIp: () -> String?) {
    private val http = Pinning.client(computer.fingerprint)
    /** Adresse qui a répondu en dernier. */
    var workingIp: String? = null
        private set

    /** L'ordinateur a changé d'adresse : on repart de celle trouvée par Bonjour. */
    fun forgetIp() { workingIp = null }

    private fun hosts(): List<String> = Addresses.usable(listOf(workingIp, knownIp(), computer.ip, computer.host))

    private fun url(host: String, path: String): String {
        val h = if (host.contains(':')) "[$host]" else host
        return "https://$h:${knownPort() ?: computer.port}$path"
    }

    private fun request(host: String, path: String) = Request.Builder().url(url(host, path)).header("Authorization", "Bearer ${computer.token}")

    private fun message(body: String?): String? = runCatching { JSONObject(body ?: "").optString("erreur").ifBlank { null } }.getOrNull()

    /** Essaie chaque adresse connue ; la première qui répond est gardée. */
    private fun <T> anyHost(block: (String) -> T): T {
        var last: IOException? = null
        for (h in hosts()) {
            try {
                val r = block(h)
                workingIp = h
                return r
            } catch (e: ServerError) {
                workingIp = h
                throw e
            } catch (e: IOException) {
                last = e
            } catch (e: IllegalArgumentException) {
                // Adresse refusée par OkHttp : on passe à la suivante au lieu de planter
                last = IOException("Adresse inutilisable : $h", e)
            }
        }
        throw last ?: IOException("Aucune adresse pour l'ordinateur")
    }

    suspend fun status(): Status = withContext(Dispatchers.IO) {
        anyHost { h ->
            http.newCall(request(h, "/v1/etat").build()).execute().use { r ->
                val body = r.body.string()
                if (!r.isSuccessful) throw ServerError(r.code, Errors.forCode(r.code, message(body)))
                val o = JSONObject(body)
                Status(o.optString("nom", computer.name), o.optString("version").ifBlank { null }, if (o.isNull("espaceLibre")) null else o.optLong("espaceLibre"),
                    if (o.isNull("reveilProgramme")) null else o.optString("reveilProgramme").ifBlank { null })
            }
        }
    }

    suspend fun inventory(source: String): List<Remote> = withContext(Dispatchers.IO) {
        anyHost { h ->
            http.newCall(request(h, "/v1/inventaire/$source").build()).execute().use { r ->
                val body = r.body.string()
                if (!r.isSuccessful) throw ServerError(r.code, Errors.forCode(r.code, message(body)))
                val a = JSONArray(body)
                (0 until a.length()).map { a.getJSONObject(it).let { o -> Remote(o.getString("nom"), o.getLong("taille"), o.getString("sha256")) } }
            }
        }
    }

    /** Noms des photos que l'ordinateur a déjà (`GET /v1/photos`). */
    suspend fun photoNames(): Set<String> = withContext(Dispatchers.IO) {
        anyHost { h ->
            http.newCall(request(h, "/v1/photos").build()).execute().use { r ->
                val body = r.body.string()
                if (!r.isSuccessful) throw ServerError(r.code, Errors.forCode(r.code, message(body)))
                val a = JSONArray(body)
                (0 until a.length()).map { a.getJSONObject(it).getString("nom").lowercase() }.toHashSet()
            }
        }
    }

    /**
     * Envoie une photo chiffrée (`PUT /v1/photos/{nom}?date=`) ; [write] écrit le contenu chiffré ([size] octets).
     * [replace] : renvoi demandé, remplace la copie de l'ordinateur (sinon une photo déjà là est passée).
     */
    suspend fun uploadPhoto(name: String, day: java.time.LocalDate, size: Long, sha256: String, replace: Boolean = false, write: (java.io.OutputStream) -> Unit) = withContext(Dispatchers.IO) {
        val body = object : RequestBody() {
            override fun contentType() = "application/octet-stream".toMediaType()
            override fun contentLength() = size
            override fun writeTo(sink: BufferedSink) { write(sink.outputStream()) }
        }
        val encoded = java.net.URLEncoder.encode(name, "UTF-8").replace("+", "%20")
        val longHttp = http.newBuilder().readTimeout(10, TimeUnit.MINUTES).writeTimeout(10, TimeUnit.MINUTES).build()
        anyHost { h ->
            longHttp.newCall(request(h, "/v1/photos/$encoded?date=$day" + if (replace) "&remplacer=1" else "").header("X-SHA256", sha256).put(body).build()).execute().use { r ->
                val text = r.body.string()
                if (r.code !in listOf(200, 201)) throw ServerError(r.code, Errors.forCode(r.code, message(text)))
            }
        }
    }

    /** Une sauvegarde gardée sur l'ordinateur (`GET /v1/fichier/{source}/{nom}`), vérifiée (SHA-256). */
    suspend fun download(source: String, name: String): ByteArray = withContext(Dispatchers.IO) {
        anyHost { h ->
            val path = "/v1/fichier/$source/" + java.net.URLEncoder.encode(name, "UTF-8").replace("+", "%20")
            http.newCall(request(h, path).build()).execute().use { r ->
                if (!r.isSuccessful) throw ServerError(r.code, Errors.forCode(r.code, message(r.body.string())))
                val data = r.body.bytes()
                val sha = java.security.MessageDigest.getInstance("SHA-256").digest(data).joinToString("") { "%02x".format(it) }
                if (r.header("x-sha256")?.lowercase()?.let { it != sha } == true) throw IOException("Fichier abîmé pendant le transfert")
                data
            }
        }
    }

    /**
     * Rendez-vous ajoutés, modifiés ou supprimés dans le calendrier de l'ordinateur (`GET /v1/calendrier/modifs`),
     * chiffrés pour Calendrimoi : on ne fait que les lui passer. null : rien à prendre (ou ordinateur trop ancien).
     */
    suspend fun calendarChanges(): ByteArray? = withContext(Dispatchers.IO) {
        anyHost { h ->
            http.newCall(request(h, "/v1/calendrier/modifs").build()).execute().use { r ->
                when {
                    r.code == 204 || r.code == 404 -> null
                    !r.isSuccessful -> throw ServerError(r.code, Errors.forCode(r.code, message(r.body.string())))
                    else -> r.body.bytes()
                }
            }
        }
    }

    /** Statistiques d'une appli pour une période (`GET /v1/stats/{source}`), en JSON brut. */
    suspend fun stats(source: String, period: String, date: String, keepPartial: Boolean = false): String = withContext(Dispatchers.IO) {
        anyHost { h ->
            http.newCall(request(h, "/v1/stats/$source?periode=$period&date=$date" + if (keepPartial) "&incompletes=oui" else "").build()).execute().use { r ->
                val body = r.body.string()
                if (!r.isSuccessful) throw ServerError(r.code, Errors.forCode(r.code, message(body)))
                body
            }
        }
    }

    /**
     * Envoie un fichier (`PUT /v1/depot/{source}/{nom}`). Renvoie le nom sous lequel l'ordinateur l'a gardé.
     * [open] est appelé pour lire le fichier (une fois par tentative).
     */
    suspend fun upload(source: String, name: String, size: Long, sha256: String, open: () -> InputStream, progress: (Long) -> Unit): String = withContext(Dispatchers.IO) {
        val body = object : RequestBody() {
            override fun contentType() = "application/octet-stream".toMediaType()
            override fun contentLength() = size
            override fun writeTo(sink: BufferedSink) {
                open().use { input ->
                    val buf = ByteArray(64 * 1024)
                    var done = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        sink.write(buf, 0, n)
                        done += n
                        progress(done)
                    }
                }
            }
        }
        val encoded = java.net.URLEncoder.encode(name, "UTF-8").replace("+", "%20")
        val longHttp = http.newBuilder().readTimeout(5, TimeUnit.MINUTES).writeTimeout(5, TimeUnit.MINUTES).build()
        anyHost { h ->
            longHttp.newCall(request(h, "/v1/depot/$source/$encoded").header("X-SHA256", sha256).put(body).build()).execute().use { r ->
                val text = r.body.string()
                if (r.code !in listOf(200, 201, 409)) throw ServerError(r.code, Errors.forCode(r.code, message(text)))
                runCatching { JSONObject(text).optString("nom") }.getOrNull()?.ifBlank { null } ?: name
            }
        }
    }

    companion object {
        fun sha256(open: () -> InputStream): String {
            val md = MessageDigest.getInstance("SHA-256")
            open().use { input ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    md.update(buf, 0, n)
                }
            }
            return md.digest().joinToString("") { "%02x".format(it) }
        }
    }
}

object Network {
    /** Le téléphone est-il sur un réseau non facturé (Wi-Fi de la maison) ? */
    fun onWifi(context: Context): Boolean {
        val cm = context.getSystemService(ConnectivityManager::class.java)
        val caps = cm.getNetworkCapabilities(cm.activeNetwork) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) &&
            (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
    }
}

/** Recherche de l'ordinateur jumelé sur le réseau (Bonjour `_entrepot._tcp`). */
object Discovery {
    /** [ip] null : annoncé, mais sans adresse utilisable (on garde celles déjà connues). */
    data class Found(val ip: String?, val port: Int)

    /** Cherche pendant [timeoutMs] l'annonce dont l'empreinte est celle de l'ordinateur jumelé. */
    @Suppress("DEPRECATION")
    suspend fun find(context: Context, fingerprint: String, timeoutMs: Long = 4000): Found? {
        val nsd = context.getSystemService(NsdManager::class.java) ?: return null
        val cm = context.getSystemService(ConnectivityManager::class.java)
        val routes = cm.getLinkProperties(cm.activeNetwork)?.routes.orEmpty().filter { !it.isDefaultRoute }
        var started: NsdManager.DiscoveryListener? = null
        try {
            return withTimeoutOrNull(timeoutMs) {
                suspendCancellableCoroutine { cont ->
                    var done = false
                    val listener = object : NsdManager.DiscoveryListener {
                        override fun onDiscoveryStarted(serviceType: String) {}
                        override fun onDiscoveryStopped(serviceType: String) {}
                        override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) { if (!done) { done = true; cont.resume(null) } }
                        override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
                        override fun onServiceLost(service: NsdServiceInfo) {}
                        override fun onServiceFound(service: NsdServiceInfo) {
                            nsd.resolveService(service, object : NsdManager.ResolveListener {
                                override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {}
                                override fun onServiceResolved(info: NsdServiceInfo) {
                                    val fp = info.attributes["fp"]?.let { String(it) }
                                    @Suppress("NewApi")
                                    val all = if (Build.VERSION.SDK_INT >= 34) info.hostAddresses else listOfNotNull(info.host)
                                    val ip = Addresses.pick(all) { a -> routes.any { it.matches(a) } }
                                    if (!done && fp.equals(fingerprint, ignoreCase = true)) {
                                        done = true
                                        cont.resume(Found(ip, info.port))
                                    }
                                }
                            })
                        }
                    }
                    started = listener
                    nsd.discoverServices("_entrepot._tcp", NsdManager.PROTOCOL_DNS_SD, listener)
                }
            }
        } finally {
            started?.let { runCatching { nsd.stopServiceDiscovery(it) } }
        }
    }
}
