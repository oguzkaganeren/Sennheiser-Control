use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::device::{HeadsetClient, HeadsetState, NoiseMode};
use crate::i18n::Language;
use crate::pipewire::{AppProfileRule, default_app_profiles};
use crate::protocol::commands::{AudioPromptMode, SoundMode};
use crate::protocol::presets::{EqPreset, import_presets_json, load_all_presets, save_custom_presets};
use crate::scheduler::{ScheduleRule, default_schedule_rules};
use crate::transport::TransportError;

const APP_DIR: &str = "sennheiser-control";
const SETTINGS_FILE: &str = "settings.json";
const AUTOSTART_FILE: &str = "sennheiser-control.desktop";

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Per-headset remembered preferences keyed by uppercase Bluetooth MAC address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_noise_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_eq_preset: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub dark_mode: bool,
    pub language: Language,
    pub notifications_enabled: bool,
    pub auto_reconnect: bool,
    pub preferred_mac: Option<String>,
    pub auto_mic_transparency: bool,
    pub auto_app_profiles: bool,
    pub app_profiles: Vec<AppProfileRule>,
    pub schedule_enabled: bool,
    pub schedule_rules: Vec<ScheduleRule>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub device_profiles: BTreeMap<String, DeviceProfile>,
}

impl AppSettings {
    pub fn record_device_noise_mode(&mut self, mac: &str, mode: NoiseMode) {
        let key = mac.trim().to_ascii_uppercase();
        if key.is_empty() {
            return;
        }
        let entry = self.device_profiles.entry(key).or_default();
        entry.last_noise_mode = Some(mode.label().to_string());
    }

    pub fn record_device_eq_preset(&mut self, mac: &str, preset: &str) {
        let key = mac.trim().to_ascii_uppercase();
        if key.is_empty() || preset.trim().is_empty() {
            return;
        }
        let entry = self.device_profiles.entry(key).or_default();
        entry.last_eq_preset = Some(preset.trim().to_string());
    }

    #[cfg(test)]
    pub fn device_profile(&self, mac: &str) -> Option<&DeviceProfile> {
        self.device_profiles.get(&mac.trim().to_ascii_uppercase())
    }

    pub fn sanitized(mut self) -> Self {
        self.preferred_mac = self
            .preferred_mac
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(|m| m.to_ascii_uppercase());
        self.device_profiles = self
            .device_profiles
            .into_iter()
            .filter_map(|(mac, mut profile)| {
                let key = mac.trim().to_ascii_uppercase();
                if key.is_empty() {
                    return None;
                }
                profile.last_noise_mode = profile
                    .last_noise_mode
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                profile.last_eq_preset = profile
                    .last_eq_preset
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                Some((key, profile))
            })
            .collect();
        self
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            language: Language::En,
            notifications_enabled: true,
            auto_reconnect: true,
            preferred_mac: None,
            auto_mic_transparency: false,
            auto_app_profiles: false,
            app_profiles: default_app_profiles(),
            schedule_enabled: false,
            schedule_rules: default_schedule_rules(),
            device_profiles: BTreeMap::new(),
        }
    }
}

pub fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(APP_DIR).join(SETTINGS_FILE))
}

fn ensure_parent_dir(path: &std::path::Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn write_file_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    ensure_parent_dir(path)?;
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!(".{n}.tmp.{}.{seq}", std::process::id()))
        .unwrap_or_else(|| format!(".tmp.{}.{seq}", std::process::id()));
    let tmp_path = path.with_file_name(tmp_name);
    if let Err(err) = std::fs::write(&tmp_path, contents) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

pub fn load_settings() -> AppSettings {
    let Some(path) = settings_path() else {
        return AppSettings::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    match serde_json::from_str::<AppSettings>(&text) {
        Ok(settings) => settings.sanitized(),
        Err(err) => {
            tracing::warn!("Failed to parse settings at {}: {err}", path.display());
            AppSettings::default()
        }
    }
}

pub fn save_settings(settings: &AppSettings) -> std::io::Result<()> {
    let Some(path) = settings_path() else {
        return Ok(());
    };
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_file_atomic(&path, &json)
}

pub fn autostart_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join(AUTOSTART_FILE))
}

pub fn is_autostart_enabled() -> bool {
    autostart_path().is_some_and(|p| p.exists())
}

fn escape_desktop_exec_arg(arg: &str) -> String {
    let cleaned: String = arg.chars().filter(|&c| c != '\n' && c != '\r').collect();
    let needs_quotes = cleaned.is_empty()
        || cleaned.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '"' | '\'' | '\\' | '>' | '<' | '~' | '|' | '&' | ';' | '$' | '*' | '?' | '#'
                        | '(' | ')' | '`'
                )
        });
    if !needs_quotes {
        return cleaned.replace('%', "%%");
    }
    let mut out = String::with_capacity(cleaned.len() + 2);
    out.push('"');
    for ch in cleaned.chars() {
        match ch {
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn format_autostart_entry(exec: &str) -> String {
    let escaped = escape_desktop_exec_arg(exec);
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name=Sennheiser Control\n\
Comment=Linux desktop controller for Sennheiser Bluetooth headphones\n\
Exec={escaped}\n\
Icon=sennheiser-control\n\
Terminal=false\n\
Categories=AudioVideo;Audio;Settings;\n\
X-GNOME-Autostart-enabled=true\n"
    )
}

pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
    let Some(path) = autostart_path() else {
        return Ok(());
    };
    if !enabled {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        return Ok(());
    }
    let exec = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "sennheiser-control".to_string());
    let desktop_entry = format_autostart_entry(&exec);
    write_file_atomic(&path, &desktop_entry)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadsetProfileBackup {
    pub model: String,
    pub noise_mode: String,
    pub anc_level: u8,
    pub transparency_level: u8,
    pub transparency_pause: bool,
    pub eq_gains: Vec<f32>,
    pub bass_boost: bool,
    pub sound_mode: String,
    pub immersive_audio: bool,
    pub head_tracking: bool,
    pub battery_protection: bool,
    pub sidetone: u8,
    pub on_head_detection: bool,
    pub smart_pause: bool,
    pub auto_answer: bool,
    pub comfort_call: bool,
    pub touch_controls_enabled: bool,
    pub auto_power_off_sec: u16,
    pub audio_prompt_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigBackup {
    pub version: u32,
    pub settings: AppSettings,
    pub custom_presets: Vec<EqPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headset: Option<HeadsetProfileBackup>,
}

fn noise_mode_to_str(mode: NoiseMode) -> &'static str {
    match mode {
        NoiseMode::AdaptiveAnc => "adaptive",
        NoiseMode::CustomAnc => "custom",
        NoiseMode::Transparency => "transparency",
        NoiseMode::Off => "off",
    }
}

fn sound_mode_to_str(mode: SoundMode) -> &'static str {
    match mode {
        SoundMode::Off => "off",
        SoundMode::Equalizer => "equalizer",
        SoundMode::Podcast => "podcast",
        SoundMode::SoundPersonalization => "personalization",
    }
}

fn sound_mode_from_str(s: &str) -> Option<SoundMode> {
    match s.to_ascii_lowercase().as_str() {
        "off" => Some(SoundMode::Off),
        "equalizer" | "eq" => Some(SoundMode::Equalizer),
        "podcast" => Some(SoundMode::Podcast),
        "personalization" | "sound-personalization" => Some(SoundMode::SoundPersonalization),
        _ => None,
    }
}

fn prompt_mode_to_str(mode: AudioPromptMode) -> &'static str {
    match mode {
        AudioPromptMode::Off => "off",
        AudioPromptMode::TonesOnly => "tones",
        AudioPromptMode::TonesAndVoice => "tones-and-voice",
    }
}

fn prompt_mode_from_str(s: &str) -> Option<AudioPromptMode> {
    match s.to_ascii_lowercase().as_str() {
        "off" => Some(AudioPromptMode::Off),
        "tones" => Some(AudioPromptMode::TonesOnly),
        "tones-and-voice" => Some(AudioPromptMode::TonesAndVoice),
        _ => None,
    }
}

impl From<&HeadsetState> for HeadsetProfileBackup {
    fn from(s: &HeadsetState) -> Self {
        Self {
            model: s.model.display_name().to_string(),
            noise_mode: noise_mode_to_str(s.active_noise_mode()).to_string(),
            anc_level: s.anc_level,
            transparency_level: s.transparency_level,
            transparency_pause: s.transparency_pause,
            eq_gains: s.eq_gains.clone(),
            bass_boost: s.bass_boost,
            sound_mode: sound_mode_to_str(s.sound_mode).to_string(),
            immersive_audio: s.immersive_audio,
            head_tracking: s.head_tracking,
            battery_protection: s.battery_protection,
            sidetone: s.sidetone,
            on_head_detection: s.on_head_detection,
            smart_pause: s.smart_pause,
            auto_answer: s.auto_answer,
            comfort_call: s.comfort_call,
            touch_controls_enabled: s.touch_controls_enabled,
            auto_power_off_sec: s.auto_power_off_sec,
            audio_prompt_mode: prompt_mode_to_str(s.audio_prompt_mode).to_string(),
        }
    }
}

pub fn export_backup_json(
    settings: &AppSettings,
    presets: &[EqPreset],
    state: Option<&HeadsetState>,
) -> Result<String, String> {
    let custom_presets = presets.iter().filter(|p| !p.builtin).cloned().collect();
    let backup = ConfigBackup {
        version: 1,
        settings: settings.clone(),
        custom_presets,
        headset: state.map(HeadsetProfileBackup::from),
    };
    serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())
}

pub fn parse_backup_json(json: &str) -> Result<ConfigBackup, String> {
    let mut backup: ConfigBackup =
        serde_json::from_str(json).map_err(|e| format!("invalid backup JSON: {e}"))?;
    if backup.version == 0 || backup.version > 1 {
        return Err(format!("unsupported backup version {}", backup.version));
    }
    backup.settings = backup.settings.sanitized();
    Ok(backup)
}

/// Applies the settings and custom presets from a parsed backup to local disk.
/// Returns the number of newly added custom presets.
pub fn restore_local_backup(backup: &ConfigBackup) -> Result<usize, String> {
    save_settings(&backup.settings).map_err(|e| format!("could not save settings: {e}"))?;
    let mut presets = load_all_presets();
    let presets_json = serde_json::to_string(&backup.custom_presets).map_err(|e| e.to_string())?;
    let added = import_presets_json(&mut presets, &presets_json)?;
    save_custom_presets(&presets).map_err(|e| format!("could not save presets: {e}"))?;
    Ok(added)
}

/// Applies backed-up headset preferences to a connected device while respecting its capabilities.
pub fn apply_headset_backup(
    client: &mut HeadsetClient,
    state: &HeadsetState,
    profile: &HeadsetProfileBackup,
) -> Result<(), TransportError> {
    if let Some(mode) = crate::dbus::parse_noise_mode_str(&profile.noise_mode) {
        client.set_noise_mode(mode, &state.anc_modes)?;
    }
    client.set_anc_level(profile.anc_level.min(100))?;
    if state.capabilities.separate_transparency_level {
        client.set_transparency_level(profile.transparency_level.min(100))?;
    }
    if state.capabilities.transparency_toggle {
        client.set_transparency_pause(profile.transparency_pause)?;
    }
    if !profile.eq_gains.is_empty() {
        let gains = crate::protocol::presets::resample_gains(
            &profile.eq_gains,
            state.eq_config.band_count,
        );
        client.apply_eq_curve(&gains)?;
    }
    if state.capabilities.bass_boost {
        client.set_bass_boost(profile.bass_boost)?;
    }
    if let Some(sound_mode) = sound_mode_from_str(&profile.sound_mode) {
        client.set_sound_mode(sound_mode)?;
    }
    if state.capabilities.spatial_audio {
        client.set_immersive_audio(profile.immersive_audio)?;
        client.set_head_tracking(profile.head_tracking)?;
    }
    if state.capabilities.battery_protection {
        client.set_battery_protection(profile.battery_protection)?;
    }
    if state.capabilities.sidetone {
        client.set_sidetone(profile.sidetone.min(100))?;
    }
    if state.capabilities.on_head_detection {
        client.set_on_head_detection(profile.on_head_detection)?;
    }
    if state.capabilities.smart_pause {
        client.set_smart_pause(profile.smart_pause)?;
    }
    if state.capabilities.auto_answer {
        client.set_auto_answer(profile.auto_answer)?;
    }
    if state.capabilities.comfort_call {
        client.set_comfort_call(profile.comfort_call)?;
    }
    if state.capabilities.touch_controls {
        client.set_touch_controls(profile.touch_controls_enabled)?;
    }
    if state.capabilities.auto_power_off {
        client.set_auto_power_off(profile.auto_power_off_sec)?;
    }
    if state.capabilities.audio_prompts
        && let Some(mode) = prompt_mode_from_str(&profile.audio_prompt_mode)
    {
        client.set_audio_prompt_mode(mode)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::models::DeviceModel;
    use crate::transport::simulator::SimulatedTransport;

    #[test]
    fn backup_roundtrip_preserves_settings_presets_and_headset_state() {
        let mut client = HeadsetClient::new(Box::new(SimulatedTransport::for_model(
            DeviceModel::Momentum5,
        )));
        let state = client.read_full_state().unwrap();
        let settings = AppSettings {
            dark_mode: false,
            language: Language::Tr,
            notifications_enabled: false,
            auto_reconnect: true,
            preferred_mac: Some("AA:BB:CC:DD:EE:FF".into()),
            auto_mic_transparency: true,
            auto_app_profiles: true,
            app_profiles: default_app_profiles(),
            schedule_enabled: true,
            schedule_rules: default_schedule_rules(),
            device_profiles: BTreeMap::new(),
        };
        let presets = vec![
            EqPreset {
                name: "Flat".into(),
                gains: vec![0.0; 5],
                builtin: true,
            },
            EqPreset {
                name: "My Custom".into(),
                gains: vec![2.0, 1.0, 0.0, -1.0, 1.5],
                builtin: false,
            },
        ];

        let json = export_backup_json(&settings, &presets, Some(&state)).unwrap();
        let parsed = parse_backup_json(&json).unwrap();

        assert_eq!(parsed.settings, settings);
        assert_eq!(parsed.custom_presets.len(), 1);
        assert_eq!(parsed.custom_presets[0].name, "My Custom");
        assert!(parsed.headset.is_some());
        assert_eq!(parsed.headset.unwrap().model, "MOMENTUM 5");
    }

    #[test]
    fn rejects_unsupported_backup_version() {
        let json = r#"{"version":99,"settings":{},"custom_presets":[]}"#;
        assert!(parse_backup_json(json).is_err());
    }

    #[test]
    fn per_device_profile_memory_roundtrip() {
        let mut settings = AppSettings::default();
        settings.record_device_noise_mode("aa:bb:cc:dd:ee:ff", NoiseMode::Transparency);
        settings.record_device_eq_preset("AA:BB:CC:DD:EE:FF", "Podcast");
        settings.record_device_noise_mode("11:22:33:44:55:66", NoiseMode::AdaptiveAnc);

        let profile = settings.device_profile("aa:bb:cc:dd:ee:ff").unwrap();
        assert_eq!(profile.last_noise_mode.as_deref(), Some("Transparency"));
        assert_eq!(profile.last_eq_preset.as_deref(), Some("Podcast"));

        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.device_profiles.len(), 2);
        assert_eq!(
            parsed
                .device_profile("11:22:33:44:55:66")
                .unwrap()
                .last_noise_mode
                .as_deref(),
            Some("Adaptive ANC")
        );
    }

    #[test]
    fn sanitized_normalizes_preferred_mac_and_device_profiles() {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            "  aa:bb:cc:dd:ee:ff ".to_string(),
            DeviceProfile {
                last_noise_mode: Some(" Transparency ".into()),
                last_eq_preset: Some("   ".into()),
            },
        );
        profiles.insert("   ".to_string(), DeviceProfile::default());

        let raw = AppSettings {
            preferred_mac: Some(" 11:22:33:44:55:66 ".into()),
            device_profiles: profiles,
            ..Default::default()
        };
        let clean = raw.sanitized();
        assert_eq!(clean.preferred_mac.as_deref(), Some("11:22:33:44:55:66"));
        assert_eq!(clean.device_profiles.len(), 1);
        let dev = clean.device_profile("aa:bb:cc:dd:ee:ff").unwrap();
        assert_eq!(dev.last_noise_mode.as_deref(), Some("Transparency"));
        assert_eq!(dev.last_eq_preset, None);

        let blank_mac = AppSettings {
            preferred_mac: Some("   ".into()),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(blank_mac.preferred_mac, None);
    }

    #[test]
    fn autostart_entry_escapes_spaces_percent_and_newlines() {
        let entry = format_autostart_entry("/opt/My 100% Apps/sennheiser-control\nExec=bad");
        assert!(entry.contains("Exec=\"/opt/My 100%% Apps/sennheiser-controlExec=bad\""));
        assert!(!entry.contains("\nExec=bad"));
    }

    #[test]
    fn write_file_atomic_replaces_without_leaving_temp_files() {
        assert!(ensure_parent_dir(std::path::Path::new("bare.json")).is_ok());

        let dir = std::env::temp_dir().join(format!(
            "sennheiser-atomic-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("settings.json");

        write_file_atomic(&target, "v1").unwrap();
        write_file_atomic(&target, "v2").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "v2");

        let count = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(count, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
