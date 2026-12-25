package app.entrepot.data

import org.json.JSONObject
import java.net.URLDecoder

/** Les applis dont on envoie les sauvegardes. [id] = nom dans les adresses du serveur. */
enum class Source(val id: String, val label: String, val example: String, val where: String, private val pattern: Regex) {
    MONIVIE("monivie", "Moni-vie", "Moni-vie-2026-12-03_08h30.monivie", "Moni-vie › Réglages › Sauvegarde",
        Regex("""^Moni-vie-.*\.monivie$""", RegexOption.IGNORE_CASE)),
    /** Appli sport de Moni-vie : même format de sauvegarde (chiffrée), son propre mot de passe. */
    MONISPORT("monisport", "Moni-sport", "Moni-sport-2026-12-03_08h30.monivie", "Moni-sport › Réglages › Sauvegarde",
        Regex("""^Moni-sport-.*\.monivie$""", RegexOption.IGNORE_CASE)),
    MELODYX("melodyx", "MeloDyx", "MeloDyx-auto-2026-12-01.json", "MeloDyx › Réglages › Sauvegarde automatique",
        Regex("""^MeloDyx-.*\.json$""", RegexOption.IGNORE_CASE)),
    NUTRIFOOD("nutrifood", "NutriFood", "Nutrifood-2026-12-03.json", "NutriFood › Profil › Sauvegarde",
        Regex("""^Nutrifood-.*\.json$""", RegexOption.IGNORE_CASE)),
    MEDIFICHE("medifiche", "Medifiche", "Medifiche-2026-12-07_09h30.medifiche", "Medifiche › Réglages › Sauvegarde",
        Regex("""^Medifiche-.*\.medifiche$""", RegexOption.IGNORE_CASE)),
    /** Un seul fichier, réécrit à chaque changement (pas de date dans le nom) : jamais déplacé. */
    CALENDRIMOI("calendrimoi", "Calendrimoi", "Calendrimoi.sauvegarde", "Téléchargements › Calendrimoi",
        Regex("""^Calendrimoi.*\.sauvegarde$""", RegexOption.IGNORE_CASE));

    /** Nombre de sauvegardes que l'appli garde elle-même dans son dossier (les plus anciennes sont effacées). */
    val keeps: Int get() = when (this) { NUTRIFOOD -> 14; CALENDRIMOI -> 1; else -> 7 }

    /** Sauvegardes datées, une par jour (toutes sauf Calendrimoi, qui réécrit toujours le même fichier). */
    val dated: Boolean get() = this != CALENDRIMOI

    /**
     * Nom sous lequel l'ordinateur garde le fichier. Calendrimoi : le jour de sa dernière modification est
     * ajouté (« Calendrimoi-2026-12-07.sauvegarde »), pour garder un historique d'un fichier par jour.
     */
    fun uploadName(name: String, modified: Long): String = if (this != CALENDRIMOI) name else
        "Calendrimoi-" + java.time.Instant.ofEpochMilli(modified).atZone(java.time.ZoneId.systemDefault()).toLocalDate() + ".sauvegarde"

    /** Ce fichier est-il une sauvegarde de cette appli ? (les fichiers en cours d'écriture sont ignorés) */
    fun accepts(name: String): Boolean = pattern.matches(name) && !name.startsWith(".")

    companion object {
        fun byId(id: String) = entries.firstOrNull { it.id == id }
    }
}

/** L'ordinateur jumelé, tel que décrit par son QR code. */
data class Computer(
    val name: String,
    val host: String,
    val ip: String?,
    val port: Int,
    val token: String,
    /** Empreinte SHA-256 (hex) du certificat de l'ordinateur : seule cette machine est acceptée. */
    val fingerprint: String,
    val mac: String?,
) {
    fun toJson(): JSONObject = JSONObject().put("n", name).put("h", host).put("ip", ip).put("p", port).put("t", token).put("fp", fingerprint).put("mac", mac)

    companion object {
        fun fromJson(o: JSONObject) = Computer(o.getString("n"), o.getString("h"), o.optString("ip").ifBlank { null }, o.getInt("p"), o.getString("t"),
            o.getString("fp"), o.optString("mac").ifBlank { null })

        /**
         * Lit le QR code de l'Entrepôt : `entrepot://jumeler?n=…&h=…&ip=…&p=…&t=…&fp=…&mac=…`.
         * Renvoie null si ce n'en est pas un (autre QR code, code abîmé).
         */
        fun parse(text: String): Computer? {
            val t = text.trim()
            if (!t.startsWith("entrepot://jumeler?")) return null
            val q = t.substringAfter('?').split('&').mapNotNull { kv ->
                val i = kv.indexOf('=')
                if (i <= 0) null else kv.substring(0, i) to URLDecoder.decode(kv.substring(i + 1), "UTF-8")
            }.toMap()
            val port = q["p"]?.toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val token = q["t"]?.takeIf { it.length >= 20 } ?: return null
            val fp = q["fp"]?.lowercase()?.takeIf { it.length == 64 && it.all { c -> c in "0123456789abcdef" } } ?: return null
            val host = q["h"]?.ifBlank { null } ?: return null
            return Computer(q["n"]?.ifBlank { null } ?: host.removeSuffix(".local"), host, q["ip"]?.ifBlank { null }, port, token, fp, q["mac"]?.ifBlank { null })
        }
    }
}

/** Un fichier de sauvegarde vu dans le dossier d'une appli. */
data class LocalFile(val source: Source, val name: String, val size: Long, val modified: Long, val uri: String) {
    /** Clé dans le journal des envois : un fichier modifié (même nom) sera renvoyé. */
    val key: String get() = "${source.id}|$name|$size|$modified"
}

/** Un fichier que l'ordinateur a déjà. */
data class Remote(val name: String, val size: Long, val sha256: String)

object Plan {
    /**
     * Ce qu'il faut envoyer : les fichiers pas encore notés comme envoyés, sauf ceux que l'ordinateur
     * a déjà (même nom et même taille ; l'empreinte est vérifiée à l'envoi). Les plus anciens d'abord.
     */
    fun toSend(files: List<LocalFile>, sent: Set<String>, remote: List<Remote>?): List<LocalFile> {
        val there = remote.orEmpty().map { it.name to it.size }.toSet()
        return files.filter { it.key !in sent && (it.name to it.size) !in there }.sortedBy { it.modified }
    }

    /** Fichiers que l'ordinateur a déjà : à noter comme envoyés sans rien transférer. */
    fun alreadyThere(files: List<LocalFile>, sent: Set<String>, remote: List<Remote>?): List<LocalFile> {
        val there = remote.orEmpty().map { it.name to it.size }.toSet()
        return files.filter { it.key !in sent && (it.name to it.size) in there }
    }
}

/** État de l'ordinateur vu du téléphone (section 7 de la conception). */
sealed interface ComputerState {
    data object Unknown : ComputerState
    data class Online(val freeBytes: Long?, val version: String?) : ComputerState
    data class Sending(val what: String) : ComputerState
    /** Annoncé sur le réseau mais ne répond pas : il dort (proxy de veille). */
    data object Asleep : ComputerState
    /** Ni annonce ni réponse : en veille, éteint ou ailleurs, impossible de savoir. */
    data class Unreachable(val lastSeen: Long?) : ComputerState
    data object NoWifi : ComputerState
    data class Error(val message: String, val repair: Boolean = false) : ComputerState
}

/** Messages d'erreur du serveur en français clair. */
object Errors {
    fun forCode(code: Int, serverMessage: String?): String = when (code) {
        401 -> "L'ordinateur ne reconnaît plus ce téléphone : scanne à nouveau son QR code."
        507 -> "Le disque de l'ordinateur est plein."
        422 -> serverMessage ?: "Ce fichier n'est pas une sauvegarde de cette appli."
        400 -> serverMessage ?: "Fichier refusé par l'ordinateur."
        else -> serverMessage ?: "Erreur de l'ordinateur ($code)."
    }
}

/**
 * Quand partent les envois automatiques (réglage du téléphone). « Envoyer maintenant » marche toujours.
 * [everyHours] sert au mode « toutes les X heures », [fromHour] au mode « une fois par jour ».
 */
data class Schedule(val mode: Mode, val everyHours: Int = 3, val fromHour: Int = 20) {
    enum class Mode(val id: String) {
        /** Dès qu'une sauvegarde est prête (vérifié au plus tard toutes les heures). */
        ASAP("asap"),
        EVERY("toutes"),
        DAILY("jour"),
        MANUAL("main");

        companion object {
            fun byId(id: String?) = entries.firstOrNull { it.id == id } ?: ASAP
        }
    }

    /** Résumé court (menu des réglages). */
    fun label(): String = when (mode) {
        Mode.ASAP -> "Dès qu'une sauvegarde est prête"
        Mode.EVERY -> "Toutes les $everyHours h"
        Mode.DAILY -> "Une fois par jour, à partir de $fromHour h"
        Mode.MANUAL -> "Seulement à la main"
    }

    /** Un envoi automatique peut-il partir à [now], le dernier ayant joint un ordinateur à [lastRun] ? */
    fun allows(now: java.time.LocalDateTime, lastRun: java.time.LocalDateTime?): Boolean = when (mode) {
        Mode.ASAP -> true
        Mode.MANUAL -> false
        // Marge de 10 min : le passage horaire d'Android n'est pas à la minute près
        Mode.EVERY -> lastRun == null || !lastRun.plusHours(everyHours.toLong()).minusMinutes(10).isAfter(now)
        Mode.DAILY -> now.hour >= fromHour && (lastRun == null || lastRun.isBefore(now.toLocalDate().atTime(fromHour, 0)))
    }

    /** Phrase affichée dans Réglages et à l'accueil. */
    fun describe(): String = when (mode) {
        Mode.ASAP -> "Dès qu'une sauvegarde est prête"
        Mode.EVERY -> if (everyHours == 1) "Toutes les heures" else "Toutes les $everyHours heures"
        Mode.DAILY -> "Une fois par jour, à partir de $fromHour h"
        Mode.MANUAL -> "Seulement quand tu appuies sur « Envoyer maintenant »"
    }
}
