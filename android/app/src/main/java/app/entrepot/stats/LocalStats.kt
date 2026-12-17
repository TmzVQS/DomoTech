package app.entrepot.stats

import android.content.Context
import android.net.Uri
import app.entrepot.data.LocalFile
import app.entrepot.data.Period
import app.entrepot.data.Report
import app.entrepot.data.Source
import app.entrepot.data.StatsPage
import app.entrepot.data.Store
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.LocalDate

/**
 * Statistiques calculées sur le téléphone, à partir de la dernière sauvegarde de chaque appli
 * (dans son dossier) : pas besoin d'ordinateur ni de jumelage. Chaque sauvegarde contient tout
 * l'historique de l'appli, la dernière suffit donc pour toutes les périodes.
 */
class LocalStats(private val context: Context, private val store: Store) {
    /** Pas de sauvegarde de cette appli sur le téléphone (ou pas de dossier choisi). */
    class NoBackup : Exception("Aucune sauvegarde sur le téléphone")
    /** Sauvegarde Moni-vie ou Moni-sport chiffrée : il faut le mot de passe. */
    class NeedPassword(val wrong: Boolean) : Exception(if (wrong) "Mot de passe incorrect" else "Mot de passe nécessaire")

    private val cache = HashMap<Source, Pair<String, Any>>()

    /** La dernière sauvegarde de l'appli (d'après la date dans le nom, puis la date du fichier). */
    fun latest(s: Source): LocalFile? = store.files(s).orEmpty().maxWithOrNull(compareBy<LocalFile>({ stamp(it.name) }, { it.modified }))

    private fun stamp(name: String): String = STAMP.find(name)?.value?.filter { it in '0'..'9' } ?: ""

    private companion object { val STAMP = Regex("""\d{4}-\d{2}-\d{2}([_ T]\d{2}h?\d{2})?""") }

    private fun load(s: Source, f: LocalFile, password: String?): Any {
        cache[s]?.let { (key, data) -> if (key == f.key) return data }
        val bytes = context.contentResolver.openInputStream(Uri.parse(f.uri))?.use { it.readBytes() } ?: throw NoBackup()
        val data: Any = when (s) {
            Source.NUTRIFOOD -> NutriFood.parse(String(bytes))
            Source.MELODYX -> MeloDyx.parse(String(bytes))
            Source.MONIVIE, Source.MONISPORT -> {
                val pw = password ?: throw NeedPassword(false)
                val zip = try { MoniVie.decrypt(bytes, pw) } catch (e: MoniVie.Problem.WrongPassword) { throw NeedPassword(true) }
                MoniVie.read(zip, context.cacheDir)
            }
            else -> throw NoBackup() // Medifiche, Calendrimoi : chiffrées, sans statistiques
        }
        cache[s] = f.key to data
        return data
    }

    /** Rapport de [s] pour la période qui contient [anchor]. */
    suspend fun page(s: Source, period: Period, anchor: LocalDate, password: String?, keepPartial: Boolean = false): StatsPage = withContext(Dispatchers.Default) {
        val f = latest(s) ?: throw NoBackup()
        val data = load(s, f, password)
        val today = LocalDate.now()
        val report: Report = when (data) {
            is NutriFood.Data -> NutriFood.report(data, period, anchor, today, keepPartial)
            is MeloDyx.Data -> MeloDyx.report(data, period, anchor, today)
            is MoniVie.Data -> MoniVie.report(data, period, anchor, today)
            else -> error("données inconnues")
        }
        val (from, to) = period.range(anchor)
        StatsPage(s.id, f.name, period, anchor.toString(), from.toString(), to.toString(), period.title(from, to), period.previousLabel(), today.toString(), report, System.currentTimeMillis())
    }
}
