package app.entrepot.stats

/** Mesures de Moni-vie : générées depuis bureau/src/metrics.rs (même ordre, mêmes libellés). */
object Metrics {
    enum class Kind { AVERAGE, TOTAL }

    data class Metric(val key: String, val label: String, val short: String, val unit: String, val category: String, val kind: Kind, val decimals: Int, val better: Int) {
        /** Valeur stockée → affichée (minutes → heures, mètres → km). */
        fun display(v: Double): Double = when (unit) { "h" -> v / 60.0; "km" -> v / 1000.0; else -> v }
    }

    val CATEGORIES = listOf("Sommeil", "Cœur et circulation", "Composition corporelle", "Respiration et température", "Activité", "Nutrition et glycémie")

    val ALL = listOf(
        Metric("sleep_score", "Score de sommeil", "Score", "/100", "Sommeil", Kind.AVERAGE, 0, 1),
        Metric("sleep_total", "Durée de sommeil", "Sommeil", "h", "Sommeil", Kind.AVERAGE, 1, 1),
        Metric("sleep_in_bed", "Temps au lit", "Au lit", "h", "Sommeil", Kind.AVERAGE, 1, 0),
        Metric("sleep_deep", "Sommeil profond", "Profond", "h", "Sommeil", Kind.AVERAGE, 1, 1),
        Metric("sleep_rem", "Sommeil paradoxal", "Paradoxal", "h", "Sommeil", Kind.AVERAGE, 1, 1),
        Metric("sleep_light", "Sommeil léger", "Léger", "h", "Sommeil", Kind.AVERAGE, 1, 0),
        Metric("sleep_awake", "Éveils pendant la nuit", "Éveillé", "min", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("sleep_efficiency", "Efficacité du sommeil", "Efficacité", "%", "Sommeil", Kind.AVERAGE, 0, 1),
        Metric("sleep_latency", "Délai d'endormissement", "Endormissement", "min", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("wakeup_count", "Nombre de réveils", "Réveils", "", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("sleep_hr", "Fréquence cardiaque nocturne", "FC nuit", "bpm", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("sleep_rr", "Respiration nocturne", "Resp. nuit", "/min", "Sommeil", Kind.AVERAGE, 0, 0),
        Metric("ahi", "Index d'apnées-hypopnées", "IAH", "/h", "Sommeil", Kind.AVERAGE, 1, -1),
        Metric("breathing_disturbances", "Perturbations respiratoires", "Perturbations", "", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("snoring", "Ronflements", "Ronflements", "min", "Sommeil", Kind.AVERAGE, 0, -1),
        Metric("core_temp", "Température corporelle (nuit)", "Temp. nuit", "°C", "Sommeil", Kind.AVERAGE, 2, 0),
        Metric("hr_resting", "Fréquence cardiaque au repos", "FC repos", "bpm", "Cœur et circulation", Kind.AVERAGE, 0, -1),
        Metric("hr_avg", "Fréquence cardiaque moyenne", "FC moy.", "bpm", "Cœur et circulation", Kind.AVERAGE, 0, 0),
        Metric("hr_min", "Fréquence cardiaque minimale", "FC min", "bpm", "Cœur et circulation", Kind.AVERAGE, 0, 0),
        Metric("hr_max", "Fréquence cardiaque maximale", "FC max", "bpm", "Cœur et circulation", Kind.AVERAGE, 0, 0),
        Metric("hr_spot", "Pouls (mesure ponctuelle)", "Pouls", "bpm", "Cœur et circulation", Kind.AVERAGE, 0, 0),
        Metric("hrv", "Variabilité cardiaque (VFC)", "VFC", "ms", "Cœur et circulation", Kind.AVERAGE, 0, 1),
        Metric("hrv_sdnn", "Variabilité cardiaque (SDNN, Apple)", "VFC SDNN", "ms", "Cœur et circulation", Kind.AVERAGE, 0, 1),
        Metric("systolic", "Tension systolique", "Systolique", "mmHg", "Cœur et circulation", Kind.AVERAGE, 0, -1),
        Metric("diastolic", "Tension diastolique", "Diastolique", "mmHg", "Cœur et circulation", Kind.AVERAGE, 0, -1),
        Metric("spo2", "Saturation en oxygène (SpO₂)", "SpO₂", "%", "Cœur et circulation", Kind.AVERAGE, 0, 1),
        Metric("pwv", "Vitesse de l'onde de pouls", "VOP", "m/s", "Cœur et circulation", Kind.AVERAGE, 1, -1),
        Metric("vascular_age", "Âge vasculaire", "Âge vasc.", "ans", "Cœur et circulation", Kind.AVERAGE, 0, -1),
        Metric("vo2max", "VO₂ max", "VO₂ max", "ml/kg/min", "Cœur et circulation", Kind.AVERAGE, 1, 1),
        Metric("weight", "Poids", "Poids", "kg", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("bmi", "Indice de masse corporelle", "IMC", "", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("fat_ratio", "Taux de masse grasse", "Masse grasse", "%", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("fat_mass", "Masse grasse", "Graisse", "kg", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("lean_mass", "Masse maigre", "Masse maigre", "kg", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("muscle_mass", "Masse musculaire", "Muscles", "kg", "Composition corporelle", Kind.AVERAGE, 1, 1),
        Metric("bone_mass", "Masse osseuse", "Os", "kg", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("water_mass", "Eau corporelle", "Eau", "kg", "Composition corporelle", Kind.AVERAGE, 1, 0),
        Metric("visceral_fat", "Graisse viscérale", "Viscérale", "", "Composition corporelle", Kind.AVERAGE, 1, -1),
        Metric("bmr", "Métabolisme de base", "Métabolisme", "kcal", "Composition corporelle", Kind.AVERAGE, 0, 0),
        Metric("metabolic_age", "Âge métabolique", "Âge métab.", "ans", "Composition corporelle", Kind.AVERAGE, 0, -1),
        Metric("resp_rate", "Fréquence respiratoire", "Respiration", "/min", "Respiration et température", Kind.AVERAGE, 1, 0),
        Metric("body_temp", "Température corporelle", "Température", "°C", "Respiration et température", Kind.AVERAGE, 1, 0),
        Metric("skin_temp", "Température cutanée", "Temp. peau", "°C", "Respiration et température", Kind.AVERAGE, 1, 0),
        Metric("skin_temp_delta", "Écart de température cutanée", "Écart temp.", "°C", "Respiration et température", Kind.AVERAGE, 2, 0),
        Metric("steps", "Pas", "Pas", "", "Activité", Kind.TOTAL, 0, 1),
        Metric("distance", "Distance", "Distance", "km", "Activité", Kind.TOTAL, 1, 1),
        Metric("floors", "Étages montés", "Étages", "", "Activité", Kind.TOTAL, 0, 1),
        Metric("active_kcal", "Calories actives", "Cal. actives", "kcal", "Activité", Kind.TOTAL, 0, 1),
        Metric("total_kcal", "Calories totales", "Cal. totales", "kcal", "Activité", Kind.TOTAL, 0, 0),
        Metric("active_min", "Temps actif", "Temps actif", "min", "Activité", Kind.TOTAL, 0, 1),
        Metric("exercise_min", "Séances de sport", "Sport", "min", "Activité", Kind.TOTAL, 0, 1),
        Metric("glucose", "Glycémie", "Glycémie", "mmol/L", "Nutrition et glycémie", Kind.AVERAGE, 1, 0),
        Metric("hydration", "Eau bue", "Eau bue", "L", "Nutrition et glycémie", Kind.TOTAL, 1, 1),
        Metric("energy_in", "Énergie consommée", "Apports", "kcal", "Nutrition et glycémie", Kind.TOTAL, 0, 0),
        Metric("protein", "Protéines", "Protéines", "g", "Nutrition et glycémie", Kind.TOTAL, 0, 0),
        Metric("carbs", "Glucides", "Glucides", "g", "Nutrition et glycémie", Kind.TOTAL, 0, 0),
        Metric("sugar", "Sucres", "Sucres", "g", "Nutrition et glycémie", Kind.TOTAL, 0, 0),
        Metric("fat", "Lipides", "Lipides", "g", "Nutrition et glycémie", Kind.TOTAL, 0, 0),
        Metric("fiber", "Fibres", "Fibres", "g", "Nutrition et glycémie", Kind.TOTAL, 0, 1),
    )

    fun byKey(key: String): Metric? = ALL.firstOrNull { it.key == key }
}
