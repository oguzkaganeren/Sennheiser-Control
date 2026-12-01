use serde::{Deserialize, Serialize};

use super::commands::{AntiWindMode, FirmwareVersion};

/// Recognized Sennheiser GAIA v3 device families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceModel {
    Momentum5,
    MomentumTrueWireless5,
    Momentum4,
    MomentumTrueWireless4,
    MomentumTrueWireless3,
    AccentumPlus,
    Accentum,
    AccentumTrueWireless,
    GenericSennheiser,
}

impl DeviceModel {
    /// Identifies a Sennheiser model from the GAIA `0x1206` Model ID or Bluetooth device name.
    pub fn detect(model_id: &str) -> Self {
        let upper = model_id.to_ascii_uppercase();
        if upper.starts_with("M5AEBT") || upper.contains("MOMENTUM 5") {
            Self::Momentum5
        } else if upper.contains("MTW5")
            || upper.contains("MTW 5")
            || upper.contains("MOMENTUM TW 5")
            || upper.contains("MOMENTUM TRUE WIRELESS 5")
        {
            Self::MomentumTrueWireless5
        } else if upper.starts_with("M4AEBT") || upper.contains("MOMENTUM 4") {
            Self::Momentum4
        } else if upper.contains("MTW4")
            || upper.contains("MTW 4")
            || upper.contains("MOMENTUM TW 4")
            || upper.contains("MOMENTUM TRUE WIRELESS 4")
        {
            Self::MomentumTrueWireless4
        } else if upper.contains("MTW3")
            || upper.contains("MTW 3")
            || upper.contains("MOMENTUM TW 3")
            || upper.contains("MOMENTUM TRUE WIRELESS 3")
        {
            Self::MomentumTrueWireless3
        } else if upper.contains("ACCENTUM PLUS") || upper.starts_with("ACAEBT") && upper.contains("PLUS") {
            Self::AccentumPlus
        } else if upper.contains("ACCENTUM TW") || upper.contains("ACCENTUM TRUE WIRELESS") {
            Self::AccentumTrueWireless
        } else if upper.contains("ACCENTUM") {
            Self::Accentum
        } else {
            Self::GenericSennheiser
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Momentum5 => "MOMENTUM 5",
            Self::MomentumTrueWireless5 => "MOMENTUM TW 5",
            Self::Momentum4 => "MOMENTUM 4",
            Self::MomentumTrueWireless4 => "MOMENTUM TW 4",
            Self::MomentumTrueWireless3 => "MOMENTUM TW 3",
            Self::AccentumPlus => "ACCENTUM Plus",
            Self::Accentum => "ACCENTUM",
            Self::AccentumTrueWireless => "ACCENTUM TW",
            Self::GenericSennheiser => "Sennheiser GAIA",
        }
    }

    pub fn form_factor(self) -> &'static str {
        match self {
            Self::MomentumTrueWireless5
            | Self::MomentumTrueWireless4
            | Self::MomentumTrueWireless3
            | Self::AccentumTrueWireless => "True Wireless",
            _ => "Over-Ear",
        }
    }

    pub fn default_eq_band_labels(self, band_count: usize) -> Vec<String> {
        match band_count {
            5 => vec![
                "63 Hz".into(),
                "250 Hz".into(),
                "1 kHz".into(),
                "4 kHz".into(),
                "8 kHz".into(),
            ],
            3 => vec!["Bass".into(), "Mid".into(), "Treble".into()],
            n => (0..n).map(|i| format!("Band {}", i + 1)).collect(),
        }
    }
}

/// Hardware-safe feature capability flags derived from model + firmware + live probing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub anc_toggle: bool,
    pub anc_blend_slider: bool,
    pub anc_adaptive: bool,
    pub anti_wind_modes: Vec<AntiWindMode>,
    pub transparency_toggle: bool,
    pub separate_transparency_level: bool,
    pub pause_on_transparency: bool,
    pub equalizer: bool,
    pub bass_boost: bool,
    pub sound_mode: bool,
    pub spatial_audio: bool,
    pub head_tracking: bool,
    pub sidetone: bool,
    pub battery_protection: bool,
    pub on_head_detection: bool,
    pub smart_pause: bool,
    pub auto_answer: bool,
    pub comfort_call: bool,
    pub touch_controls: bool,
    pub auto_power_off: bool,
    pub audio_prompts: bool,
    pub multipoint_connect: bool,
    pub max_name_bytes: usize,
}

impl DeviceCapabilities {
    pub fn for_model(model: DeviceModel, firmware: Option<FirmwareVersion>) -> Self {
        let m4_fw_3x = firmware.is_none_or(|fw| fw.major >= 3);
        match model {
            DeviceModel::Momentum5 => Self {
                anc_toggle: true,
                anc_blend_slider: true,
                anc_adaptive: true,
                anti_wind_modes: vec![AntiWindMode::Off, AntiWindMode::Maximum],
                transparency_toggle: true,
                separate_transparency_level: true,
                pause_on_transparency: true,
                equalizer: true,
                bass_boost: true,
                sound_mode: true,
                spatial_audio: true,
                head_tracking: true,
                sidetone: true,
                battery_protection: true,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: true,
                comfort_call: true,
                touch_controls: true,
                auto_power_off: true,
                audio_prompts: true,
                multipoint_connect: false,
                max_name_bytes: 16,
            },
            DeviceModel::MomentumTrueWireless5 => Self {
                anc_toggle: true,
                anc_blend_slider: true,
                anc_adaptive: true,
                anti_wind_modes: vec![AntiWindMode::Off, AntiWindMode::Maximum, AntiWindMode::Automatic],
                transparency_toggle: true,
                separate_transparency_level: true,
                pause_on_transparency: true,
                equalizer: true,
                bass_boost: true,
                sound_mode: true,
                spatial_audio: true,
                head_tracking: true,
                sidetone: true,
                battery_protection: true,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: true,
                comfort_call: true,
                touch_controls: true,
                auto_power_off: true,
                audio_prompts: true,
                multipoint_connect: false,
                max_name_bytes: 16,
            },
            DeviceModel::Momentum4 => Self {
                anc_toggle: true,
                anc_blend_slider: true,
                anc_adaptive: true,
                anti_wind_modes: vec![AntiWindMode::Off, AntiWindMode::Automatic, AntiWindMode::Maximum],
                transparency_toggle: true,
                separate_transparency_level: false,
                pause_on_transparency: true,
                equalizer: true,
                bass_boost: m4_fw_3x,
                sound_mode: true,
                spatial_audio: false,
                head_tracking: false,
                sidetone: false,
                battery_protection: false, // Never send 0x060A/0x060B on M4
                on_head_detection: true,
                smart_pause: true,
                auto_answer: true,
                comfort_call: true,
                touch_controls: true,
                auto_power_off: true,
                audio_prompts: true,
                multipoint_connect: true,
                max_name_bytes: 30,
            },
            DeviceModel::MomentumTrueWireless4 | DeviceModel::MomentumTrueWireless3 => Self {
                anc_toggle: true,
                anc_blend_slider: false,
                anc_adaptive: true,
                anti_wind_modes: vec![AntiWindMode::Off, AntiWindMode::Maximum],
                transparency_toggle: true,
                separate_transparency_level: true,
                pause_on_transparency: true,
                equalizer: true,
                bass_boost: true,
                sound_mode: true,
                spatial_audio: false,
                head_tracking: false,
                sidetone: true,
                battery_protection: model == DeviceModel::MomentumTrueWireless4,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: true,
                comfort_call: false,
                touch_controls: true,
                auto_power_off: true,
                audio_prompts: true,
                multipoint_connect: false,
                max_name_bytes: 30,
            },
            DeviceModel::AccentumPlus
            | DeviceModel::Accentum
            | DeviceModel::AccentumTrueWireless
            | DeviceModel::GenericSennheiser => Self {
                anc_toggle: true,
                anc_blend_slider: true,
                anc_adaptive: model == DeviceModel::AccentumPlus,
                anti_wind_modes: vec![AntiWindMode::Off, AntiWindMode::Maximum],
                transparency_toggle: true,
                separate_transparency_level: model == DeviceModel::AccentumTrueWireless,
                pause_on_transparency: false,
                equalizer: true,
                bass_boost: true,
                sound_mode: true,
                spatial_audio: false,
                head_tracking: false,
                sidetone: true,
                battery_protection: false,
                on_head_detection: model == DeviceModel::AccentumPlus,
                smart_pause: model == DeviceModel::AccentumPlus,
                auto_answer: false,
                comfort_call: false,
                touch_controls: model != DeviceModel::Accentum,
                auto_power_off: true,
                audio_prompts: true,
                multipoint_connect: false,
                max_name_bytes: 30,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_detection_covers_m5_mtw5_m4_accentum() {
        assert_eq!(DeviceModel::detect("M5AEBT Black"), DeviceModel::Momentum5);
        assert_eq!(DeviceModel::detect("MOMENTUM 5"), DeviceModel::Momentum5);
        assert_eq!(DeviceModel::detect("MTW5 Graphite"), DeviceModel::MomentumTrueWireless5);
        assert_eq!(DeviceModel::detect("MOMENTUM TW 5"), DeviceModel::MomentumTrueWireless5);
        assert_eq!(DeviceModel::detect("M4AEBT Black"), DeviceModel::Momentum4);
        assert_eq!(DeviceModel::detect("ACCENTUM Plus"), DeviceModel::AccentumPlus);
    }

    #[test]
    fn m4_disables_battery_protection_and_spatial() {
        let caps = DeviceCapabilities::for_model(DeviceModel::Momentum4, Some(FirmwareVersion { major: 3, minor: 38, patch: 3 }));
        assert!(!caps.battery_protection);
        assert!(!caps.spatial_audio);
        assert!(caps.bass_boost);

        let caps_m5 = DeviceCapabilities::for_model(DeviceModel::Momentum5, Some(FirmwareVersion { major: 6, minor: 21, patch: 5 }));
        assert!(caps_m5.battery_protection);
        assert!(caps_m5.spatial_audio);
        assert!(caps_m5.separate_transparency_level);
    }
}
