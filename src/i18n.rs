use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Tr,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Tr => "TR",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::En => Self::Tr,
            Self::Tr => Self::En,
        }
    }
}

pub fn nav_title(lang: Language, key: &str) -> &'static str {
    match (lang, key) {
        (Language::Tr, "overview") => "Genel Bakış",
        (Language::Tr, "noise") => "Gürültü Kontrolü",
        (Language::Tr, "eq") => "Ekolayzer",
        (Language::Tr, "controls") => "Kontroller & Cihaz",
        (Language::Tr, "connections") => "Bağlantılar",
        (_, "overview") => "Overview",
        (_, "noise") => "Noise Control",
        (_, "eq") => "Equalizer",
        (_, "controls") => "Controls & Device",
        (_, "connections") => "Connections",
        _ => "Overview",
    }
}

pub fn nav_subtitle(lang: Language, key: &str) -> &'static str {
    match (lang, key) {
        (Language::Tr, "overview") => "Canlı durum, hızlı gürültü geçişi ve akustik presetler",
        (Language::Tr, "noise") => "Aktif gürültü engelleme, şeffaflık ve rüzgar azaltma",
        (Language::Tr, "eq") => "Çok bantlı eğri, presetler, bas güçlendirme ve uzamsal ses",
        (Language::Tr, "controls") => "Dokunmatik kontroller, sensörler, çağrılar ve masaüstü otomasyonu",
        (Language::Tr, "connections") => "Yerel Bluetooth RFCOMM cihazları, simülatör ve multipoint",
        (_, "overview") => "Live telemetry, quick noise switching, and acoustic presets",
        (_, "noise") => "Active noise cancellation, ambient pass-through, and wind reduction",
        (_, "eq") => "Multi-band parametric curve, presets, bass boost, and spatial audio",
        (_, "controls") => "Touch surfaces, wear sensors, call handling, and battery health",
        (_, "connections") => "Local Bluetooth RFCOMM devices, virtual simulator, and multipoint",
        _ => "",
    }
}

pub fn t<'a>(lang: Language, en: &'a str, tr: &'a str) -> &'a str {
    match lang {
        Language::En => en,
        Language::Tr => tr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_language_and_translates_nav() {
        assert_eq!(Language::En.toggled(), Language::Tr);
        assert_eq!(Language::Tr.toggled(), Language::En);
        assert_eq!(nav_title(Language::En, "noise"), "Noise Control");
        assert_eq!(nav_title(Language::Tr, "noise"), "Gürültü Kontrolü");
    }
}
