package app.entrepot.apps.data

import android.content.Context
import app.entrepot.BuildConfig
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Réglages de Dépôt. */
class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("depot", Context.MODE_PRIVATE)

    private val _owners = MutableStateFlow(
        (sp.getString("owners", null)?.let { runCatching { Accounts.decode(it) }.getOrNull() }
            // Versions 1.0.x : un seul compte
            ?: listOfNotNull((sp.getString("owner", null) ?: BuildConfig.DEFAULT_OWNER).ifBlank { null }))
            .let { migrateRenamed(it) }
    )

    /**
     * Le compte des applis a changé de nom (2026-12) : l'ancien nom, gardé dans les réglages, est remplacé
     * par le nouveau (reconnu par son empreinte, pour ne pas l'écrire ici).
     */
    private fun migrateRenamed(list: List<String>): List<String> {
        if (list.none { it.lowercase().hashCode() == RENAMED }) return list
        val out = list.map { if (it.lowercase().hashCode() == RENAMED) BuildConfig.DEFAULT_OWNER else it }.distinctBy { it.lowercase() }
        sp.edit().putString("owners", Accounts.encode(out)).apply()
        return out
    }
    /** Comptes GitHub suivis : leurs applis Android sont proposées. */
    val owners: StateFlow<List<String>> = _owners.asStateFlow()
    fun setOwners(v: List<String>) { sp.edit().putString("owners", Accounts.encode(v)).apply(); _owners.value = v }

    private val _autoCheck = MutableStateFlow(sp.getBoolean("autoCheck", true))
    /** Vérifie régulièrement en arrière-plan et prévient par une notification. */
    val autoCheck: StateFlow<Boolean> = _autoCheck.asStateFlow()
    fun setAutoCheck(v: Boolean) { sp.edit().putBoolean("autoCheck", v).apply(); _autoCheck.value = v }

    private val _autoInstall = MutableStateFlow(sp.getBoolean("autoInstall", true))
    /** En Wi-Fi, installe tout seul les mises à jour qu'Android accepte sans confirmation. */
    val autoInstall: StateFlow<Boolean> = _autoInstall.asStateFlow()
    fun setAutoInstall(v: Boolean) { sp.edit().putBoolean("autoInstall", v).apply(); _autoInstall.value = v }

    private val _downloads = MutableStateFlow(sp.getInt("downloads", 6).coerceIn(1, 6))
    /** Nombre de téléchargements en même temps (1 à 6). */
    val downloads: StateFlow<Int> = _downloads.asStateFlow()
    fun setDownloads(v: Int) { val n = v.coerceIn(1, 6); sp.edit().putInt("downloads", n).apply(); _downloads.value = n }

    private val _keepScreenOn = MutableStateFlow(sp.getBoolean("keepScreenOn", true))
    /** Écran gardé allumé pendant les téléchargements et installations (Dépôt ouvert). */
    val keepScreenOn: StateFlow<Boolean> = _keepScreenOn.asStateFlow()
    fun setKeepScreenOn(v: Boolean) { sp.edit().putBoolean("keepScreenOn", v).apply(); _keepScreenOn.value = v }

    private val _cooldown = MutableStateFlow(sp.getInt("cooldown", 10))
    /** Délai minimal entre deux vérifications à la main (0 : aucun), pour ménager la limite de GitHub. */
    val cooldown: StateFlow<Int> = _cooldown.asStateFlow()
    fun setCooldown(v: Int) { sp.edit().putInt("cooldown", v).apply(); _cooldown.value = v }

    private val _lastCheck = MutableStateFlow(sp.getLong("lastCheck", 0L))
    val lastCheck: StateFlow<Long> = _lastCheck.asStateFlow()
    fun setLastCheck(v: Long) { sp.edit().putLong("lastCheck", v).apply(); _lastCheck.value = v }

    /** Mises à jour déjà signalées par notification (« dépôt@version ») : pas de rappel en double. */
    var notified: Set<String>
        get() = sp.getStringSet("notified", emptySet()).orEmpty()
        set(v) { sp.edit().putStringSet("notified", v).apply() }

    private companion object { const val RENAMED = 112148406 }
}
