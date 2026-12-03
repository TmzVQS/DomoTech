//! Mesures de Moni-vie (générées depuis TmzVQS/Monivie, data/Metric.kt) : clé, nom, unité, famille.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Average,
    Total,
}

#[derive(Clone, Copy, Debug)]
pub struct Metric {
    pub key: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    pub unit: &'static str,
    pub category: &'static str,
    pub kind: Kind,
    pub decimals: usize,
    /// +1 : une hausse est plutôt bonne ; -1 : une baisse ; 0 : neutre.
    pub better: i8,
}

impl Metric {
    /// Valeur stockée → affichée (minutes → heures, mètres → km).
    pub fn display(&self, v: f64) -> f64 {
        match self.unit {
            "h" => v / 60.0,
            "km" => v / 1000.0,
            _ => v,
        }
    }
}

pub const CATEGORIES: [&str; 6] = ["Sommeil", "Cœur et circulation", "Composition corporelle", "Respiration et température", "Activité", "Nutrition et glycémie"];

pub const METRICS: &[Metric] = &[
    Metric { key: "sleep_score", label: "Score de sommeil", short: "Score", unit: "/100", category: "Sommeil", kind: Kind::Average, decimals: 0, better: 1 },
    Metric { key: "sleep_total", label: "Durée de sommeil", short: "Sommeil", unit: "h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: 1 },
    Metric { key: "sleep_in_bed", label: "Temps au lit", short: "Au lit", unit: "h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "sleep_deep", label: "Sommeil profond", short: "Profond", unit: "h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: 1 },
    Metric { key: "sleep_rem", label: "Sommeil paradoxal", short: "Paradoxal", unit: "h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: 1 },
    Metric { key: "sleep_light", label: "Sommeil léger", short: "Léger", unit: "h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "sleep_awake", label: "Éveils pendant la nuit", short: "Éveillé", unit: "min", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "sleep_efficiency", label: "Efficacité du sommeil", short: "Efficacité", unit: "%", category: "Sommeil", kind: Kind::Average, decimals: 0, better: 1 },
    Metric { key: "sleep_latency", label: "Délai d'endormissement", short: "Endormissement", unit: "min", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "wakeup_count", label: "Nombre de réveils", short: "Réveils", unit: "", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "sleep_hr", label: "Fréquence cardiaque nocturne", short: "FC nuit", unit: "bpm", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "sleep_rr", label: "Respiration nocturne", short: "Resp. nuit", unit: "/min", category: "Sommeil", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "ahi", label: "Index d'apnées-hypopnées", short: "IAH", unit: "/h", category: "Sommeil", kind: Kind::Average, decimals: 1, better: -1 },
    Metric { key: "breathing_disturbances", label: "Perturbations respiratoires", short: "Perturbations", unit: "", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "snoring", label: "Ronflements", short: "Ronflements", unit: "min", category: "Sommeil", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "core_temp", label: "Température corporelle (nuit)", short: "Temp. nuit", unit: "°C", category: "Sommeil", kind: Kind::Average, decimals: 2, better: 0 },
    Metric { key: "hr_resting", label: "Fréquence cardiaque au repos", short: "FC repos", unit: "bpm", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "hr_avg", label: "Fréquence cardiaque moyenne", short: "FC moy.", unit: "bpm", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "hr_min", label: "Fréquence cardiaque minimale", short: "FC min", unit: "bpm", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "hr_max", label: "Fréquence cardiaque maximale", short: "FC max", unit: "bpm", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "hr_spot", label: "Pouls (mesure ponctuelle)", short: "Pouls", unit: "bpm", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "hrv", label: "Variabilité cardiaque (VFC)", short: "VFC", unit: "ms", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 1 },
    Metric { key: "hrv_sdnn", label: "Variabilité cardiaque (SDNN, Apple)", short: "VFC SDNN", unit: "ms", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 1 },
    Metric { key: "systolic", label: "Tension systolique", short: "Systolique", unit: "mmHg", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "diastolic", label: "Tension diastolique", short: "Diastolique", unit: "mmHg", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "spo2", label: "Saturation en oxygène (SpO₂)", short: "SpO₂", unit: "%", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: 1 },
    Metric { key: "pwv", label: "Vitesse de l'onde de pouls", short: "VOP", unit: "m/s", category: "Cœur et circulation", kind: Kind::Average, decimals: 1, better: -1 },
    Metric { key: "vascular_age", label: "Âge vasculaire", short: "Âge vasc.", unit: "ans", category: "Cœur et circulation", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "vo2max", label: "VO₂ max", short: "VO₂ max", unit: "ml/kg/min", category: "Cœur et circulation", kind: Kind::Average, decimals: 1, better: 1 },
    Metric { key: "weight", label: "Poids", short: "Poids", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "bmi", label: "Indice de masse corporelle", short: "IMC", unit: "", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "fat_ratio", label: "Taux de masse grasse", short: "Masse grasse", unit: "%", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "fat_mass", label: "Masse grasse", short: "Graisse", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "lean_mass", label: "Masse maigre", short: "Masse maigre", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "muscle_mass", label: "Masse musculaire", short: "Muscles", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 1 },
    Metric { key: "bone_mass", label: "Masse osseuse", short: "Os", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "water_mass", label: "Eau corporelle", short: "Eau", unit: "kg", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "visceral_fat", label: "Graisse viscérale", short: "Viscérale", unit: "", category: "Composition corporelle", kind: Kind::Average, decimals: 1, better: -1 },
    Metric { key: "bmr", label: "Métabolisme de base", short: "Métabolisme", unit: "kcal", category: "Composition corporelle", kind: Kind::Average, decimals: 0, better: 0 },
    Metric { key: "metabolic_age", label: "Âge métabolique", short: "Âge métab.", unit: "ans", category: "Composition corporelle", kind: Kind::Average, decimals: 0, better: -1 },
    Metric { key: "resp_rate", label: "Fréquence respiratoire", short: "Respiration", unit: "/min", category: "Respiration et température", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "body_temp", label: "Température corporelle", short: "Température", unit: "°C", category: "Respiration et température", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "skin_temp", label: "Température cutanée", short: "Temp. peau", unit: "°C", category: "Respiration et température", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "skin_temp_delta", label: "Écart de température cutanée", short: "Écart temp.", unit: "°C", category: "Respiration et température", kind: Kind::Average, decimals: 2, better: 0 },
    Metric { key: "steps", label: "Pas", short: "Pas", unit: "", category: "Activité", kind: Kind::Total, decimals: 0, better: 1 },
    Metric { key: "distance", label: "Distance", short: "Distance", unit: "km", category: "Activité", kind: Kind::Total, decimals: 1, better: 1 },
    Metric { key: "floors", label: "Étages montés", short: "Étages", unit: "", category: "Activité", kind: Kind::Total, decimals: 0, better: 1 },
    Metric { key: "active_kcal", label: "Calories actives", short: "Cal. actives", unit: "kcal", category: "Activité", kind: Kind::Total, decimals: 0, better: 1 },
    Metric { key: "total_kcal", label: "Calories totales", short: "Cal. totales", unit: "kcal", category: "Activité", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "active_min", label: "Temps actif", short: "Temps actif", unit: "min", category: "Activité", kind: Kind::Total, decimals: 0, better: 1 },
    Metric { key: "exercise_min", label: "Séances de sport", short: "Sport", unit: "min", category: "Activité", kind: Kind::Total, decimals: 0, better: 1 },
    Metric { key: "glucose", label: "Glycémie", short: "Glycémie", unit: "mmol/L", category: "Nutrition et glycémie", kind: Kind::Average, decimals: 1, better: 0 },
    Metric { key: "hydration", label: "Eau bue", short: "Eau bue", unit: "L", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 1, better: 1 },
    Metric { key: "energy_in", label: "Énergie consommée", short: "Apports", unit: "kcal", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "protein", label: "Protéines", short: "Protéines", unit: "g", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "carbs", label: "Glucides", short: "Glucides", unit: "g", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "sugar", label: "Sucres", short: "Sucres", unit: "g", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "fat", label: "Lipides", short: "Lipides", unit: "g", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 0 },
    Metric { key: "fiber", label: "Fibres", short: "Fibres", unit: "g", category: "Nutrition et glycémie", kind: Kind::Total, decimals: 0, better: 1 },
];

pub fn by_key(key: &str) -> Option<&'static Metric> {
    METRICS.iter().find(|m| m.key == key)
}
