package app.entrepot.net

import app.entrepot.BuildConfig
import okhttp3.OkHttpClient
import java.util.concurrent.TimeUnit

/** Client HTTP pour GitHub (mises à jour) : pas de cookies, pas d'identifiant, juste le nom de l'appli. */
object Http {
    val userAgent = "Entrepot/${BuildConfig.VERSION_NAME} (+https://github.com/TmzVQS/EntrepotMacDroid)"

    val client: OkHttpClient by lazy {
        OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).readTimeout(30, TimeUnit.SECONDS).build()
    }
}
