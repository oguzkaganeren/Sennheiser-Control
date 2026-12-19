use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::device::NoiseMode;

/// User-configurable rule mapping an active PipeWire playback app to an ANC mode and/or EQ preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppProfileRule {
    pub app_pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_preset: Option<String>,
}

pub fn default_app_profiles() -> Vec<AppProfileRule> {
    vec![
        AppProfileRule {
            app_pattern: "discord".into(),
            noise_mode: Some("transparency".into()),
            eq_preset: Some("Podcast".into()),
        },
        AppProfileRule {
            app_pattern: "zoom".into(),
            noise_mode: Some("transparency".into()),
            eq_preset: Some("Podcast".into()),
        },
        AppProfileRule {
            app_pattern: "spotify".into(),
            noise_mode: None,
            eq_preset: Some("Bass Boost".into()),
        },
    ]
}

/// Snapshot of relevant live PipeWire audio graph state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipeWireSnapshot {
    pub active_playback_apps: Vec<String>,
    pub mic_active: bool,
    pub bluez_codec: Option<String>,
    pub available: bool,
}

impl PipeWireSnapshot {
    /// Returns a compact human-readable codec name (e.g. `aptx_adaptive` → `aptX Adaptive`).
    pub fn formatted_codec(&self) -> Option<String> {
        let raw = self.bluez_codec.as_deref()?;
        let label = match raw.to_ascii_lowercase().as_str() {
            "aptx_adaptive" | "aptx-adaptive" => "aptX Adaptive",
            "aptx_hd" | "aptx-hd" => "aptX HD",
            "aptx_ll" | "aptx-ll" => "aptX LL",
            "aptx" => "aptX",
            "ldac" => "LDAC",
            "aac" => "AAC",
            "sbc_xq" | "sbc-xq" => "SBC-XQ",
            "sbc" => "SBC",
            "msbc" => "mSBC (HFP)",
            "cvsd" => "CVSD (HFP)",
            other => return Some(other.to_string()),
        };
        Some(label.to_string())
    }
}

/// Queries the running PipeWire graph and prefers the BlueZ sink matching `target_mac`.
pub fn query_pipewire_for_mac(target_mac: Option<&str>) -> PipeWireSnapshot {
    let Ok(output) = Command::new("pw-dump").output() else {
        return PipeWireSnapshot::default();
    };
    if !output.status.success() {
        return PipeWireSnapshot::default();
    }
    let Ok(text) = std::str::from_utf8(&output.stdout) else {
        return PipeWireSnapshot::default();
    };
    parse_pw_dump_for_mac(text, target_mac)
}

/// Parses `pw-dump` JSON output into active playback apps, mic activity, and BlueZ codec.
#[cfg(test)]
pub fn parse_pw_dump(json: &str) -> PipeWireSnapshot {
    parse_pw_dump_for_mac(json, None)
}

/// Parses `pw-dump` JSON output, preferring the BlueZ sink matching `target_mac` when provided.
pub fn parse_pw_dump_for_mac(json: &str, target_mac: Option<&str>) -> PipeWireSnapshot {
    let Ok(items) = serde_json::from_str::<Vec<Value>>(json) else {
        return PipeWireSnapshot::default();
    };

    let mut snap = PipeWireSnapshot {
        available: true,
        ..Default::default()
    };
    let mut matched_target_sink = false;
    let target_mac_norm = target_mac.map(|m| m.trim().to_ascii_uppercase());

    for item in items {
        let obj_type = item.get("type").and_then(Value::as_str).unwrap_or("");
        if obj_type != "PipeWire:Interface:Node" {
            continue;
        }
        let Some(info) = item.get("info") else {
            continue;
        };
        let state = info.get("state").and_then(Value::as_str).unwrap_or("");
        let Some(props) = info.get("props") else {
            continue;
        };
        let media_class = props
            .get("media.class")
            .and_then(Value::as_str)
            .unwrap_or("");

        // Capture active Bluetooth sink codec, preferring the connected headset MAC if known.
        if media_class == "Audio/Sink"
            && let Some(codec) = props.get("api.bluez5.codec").and_then(Value::as_str)
            && !codec.is_empty()
        {
            let sink_mac = props
                .get("api.bluez5.address")
                .and_then(Value::as_str)
                .map(|m| m.trim().to_ascii_uppercase());
            let is_target = target_mac_norm.is_some() && sink_mac == target_mac_norm;
            if is_target {
                snap.bluez_codec = Some(codec.to_string());
                matched_target_sink = true;
            } else if !matched_target_sink && (state == "running" || snap.bluez_codec.is_none()) {
                snap.bluez_codec = Some(codec.to_string());
            }
        }

        // Only consider actively running streams for automation
        if state != "running" {
            continue;
        }

        if media_class == "Stream/Input/Audio" {
            snap.mic_active = true;
        } else if media_class == "Stream/Output/Audio" {
            let app_name = props
                .get("application.name")
                .or_else(|| props.get("node.name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(name) = app_name
                && !snap
                    .active_playback_apps
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(name))
            {
                snap.active_playback_apps.push(name.to_string());
            }
        }
    }

    snap
}

/// Automation actions emitted on PipeWire state transitions (fired once per transition).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipeWireAction {
    SetNoiseMode { mode: NoiseMode, reason: String },
    SetEqPreset { preset: String, reason: String },
}

/// Tracks mic activity and active app profile rule so commands only fire on transitions.
#[derive(Debug, Default)]
pub struct PipeWireAutomator {
    mic_was_active: bool,
    saved_noise_mode: Option<NoiseMode>,
    saved_app_noise_mode: Option<NoiseMode>,
    saved_app_eq_preset: Option<String>,
    last_matched_rule: Option<String>,
}

impl PipeWireAutomator {
    pub fn evaluate_with_eq(
        &mut self,
        snap: &PipeWireSnapshot,
        current_noise_mode: NoiseMode,
        current_eq_preset: Option<&str>,
        auto_mic_transparency: bool,
        auto_app_profiles: bool,
        rules: &[AppProfileRule],
    ) -> Vec<PipeWireAction> {
        let mut actions = Vec::new();
        if !snap.available {
            return actions;
        }

        // 1. Microphone auto-transparency (highest priority while in a call)
        if auto_mic_transparency {
            if snap.mic_active && !self.mic_was_active {
                self.mic_was_active = true;
                if current_noise_mode != NoiseMode::Transparency {
                    self.saved_noise_mode = Some(current_noise_mode);
                    actions.push(PipeWireAction::SetNoiseMode {
                        mode: NoiseMode::Transparency,
                        reason: "Microphone active".into(),
                    });
                }
                return actions;
            } else if !snap.mic_active && self.mic_was_active {
                self.mic_was_active = false;
                if let Some(prev) = self.saved_noise_mode.take() {
                    actions.push(PipeWireAction::SetNoiseMode {
                        mode: prev,
                        reason: "Microphone idle — restored mode".into(),
                    });
                }
            }
        } else {
            self.mic_was_active = snap.mic_active;
            self.saved_noise_mode = None;
        }

        if snap.mic_active && auto_mic_transparency {
            return actions;
        }

        // 2. Per-app EQ/ANC profiles
        if !auto_app_profiles {
            self.last_matched_rule = None;
            self.saved_app_noise_mode = None;
            self.saved_app_eq_preset = None;
            return actions;
        }

        let matched = rules.iter().find(|rule| {
            let pat = rule.app_pattern.to_ascii_lowercase();
            !pat.is_empty()
                && snap
                    .active_playback_apps
                    .iter()
                    .any(|app| app.to_ascii_lowercase().contains(&pat))
        });

        match matched {
            Some(rule) => {
                if self.last_matched_rule.as_deref() == Some(rule.app_pattern.as_str()) {
                    return actions;
                }
                let entering_from_idle = self.last_matched_rule.is_none();
                self.last_matched_rule = Some(rule.app_pattern.clone());
                let reason = format!("App profile: {}", rule.app_pattern);
                if let Some(mode_str) = rule.noise_mode.as_deref()
                    && let Some(mode) = crate::dbus::parse_noise_mode_str(mode_str)
                {
                    if entering_from_idle && current_noise_mode != mode {
                        self.saved_app_noise_mode = Some(current_noise_mode);
                    }
                    actions.push(PipeWireAction::SetNoiseMode {
                        mode,
                        reason: reason.clone(),
                    });
                }
                if let Some(preset) = rule.eq_preset.as_deref()
                    && !preset.trim().is_empty()
                {
                    let target_preset = preset.trim();
                    if entering_from_idle
                        && let Some(prev_eq) = current_eq_preset
                        && !prev_eq.eq_ignore_ascii_case(target_preset)
                    {
                        self.saved_app_eq_preset = Some(prev_eq.to_string());
                    }
                    actions.push(PipeWireAction::SetEqPreset {
                        preset: target_preset.to_string(),
                        reason,
                    });
                }
            }
            None => {
                if self.last_matched_rule.take().is_some() {
                    if let Some(prev_mode) = self.saved_app_noise_mode.take() {
                        actions.push(PipeWireAction::SetNoiseMode {
                            mode: prev_mode,
                            reason: "App profile ended — restored mode".into(),
                        });
                    }
                    if let Some(prev_eq) = self.saved_app_eq_preset.take() {
                        actions.push(PipeWireAction::SetEqPreset {
                            preset: prev_eq,
                            reason: "App profile ended — restored EQ".into(),
                        });
                    }
                }
            }
        }

        actions
    }

    #[cfg(test)]
    pub fn evaluate(
        &mut self,
        snap: &PipeWireSnapshot,
        current_noise_mode: NoiseMode,
        auto_mic_transparency: bool,
        auto_app_profiles: bool,
        rules: &[AppProfileRule],
    ) -> Vec<PipeWireAction> {
        self.evaluate_with_eq(
            snap,
            current_noise_mode,
            None,
            auto_mic_transparency,
            auto_app_profiles,
            rules,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pw_dump_nodes_and_bluez_codec() {
        let sample = r#"[
            {
                "type": "PipeWire:Interface:Node",
                "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Audio/Sink",
                        "api.bluez5.codec": "aptx_adaptive"
                    }
                }
            },
            {
                "type": "PipeWire:Interface:Node",
                "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Output/Audio",
                        "application.name": "Spotify"
                    }
                }
            },
            {
                "type": "PipeWire:Interface:Node",
                "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Input/Audio",
                        "application.name": "Discord"
                    }
                }
            }
        ]"#;

        let snap = parse_pw_dump(sample);
        assert!(snap.available);
        assert!(snap.mic_active);
        assert_eq!(snap.active_playback_apps, vec!["Spotify".to_string()]);
        assert_eq!(snap.formatted_codec().as_deref(), Some("aptX Adaptive"));
    }

    #[test]
    fn automator_switches_on_mic_and_restores_previous_mode() {
        let mut auto = PipeWireAutomator::default();
        let rules = default_app_profiles();

        let call_snap = PipeWireSnapshot {
            available: true,
            mic_active: true,
            active_playback_apps: vec!["Zoom".into()],
            bluez_codec: None,
        };
        let actions = auto.evaluate(&call_snap, NoiseMode::AdaptiveAnc, true, true, &rules);
        assert_eq!(
            actions,
            vec![PipeWireAction::SetNoiseMode {
                mode: NoiseMode::Transparency,
                reason: "Microphone active".into(),
            }]
        );

        // No duplicate event while mic stays active
        assert!(
            auto.evaluate(&call_snap, NoiseMode::Transparency, true, true, &rules)
                .is_empty()
        );

        // Restores Adaptive ANC when call ends
        let idle_snap = PipeWireSnapshot {
            available: true,
            mic_active: false,
            active_playback_apps: vec![],
            bluez_codec: None,
        };
        let restore = auto.evaluate(&idle_snap, NoiseMode::Transparency, true, true, &rules);
        assert_eq!(
            restore,
            vec![PipeWireAction::SetNoiseMode {
                mode: NoiseMode::AdaptiveAnc,
                reason: "Microphone idle — restored mode".into(),
            }]
        );
    }

    #[test]
    fn automator_applies_app_profile_once() {
        let mut auto = PipeWireAutomator::default();
        let rules = default_app_profiles();
        let snap = PipeWireSnapshot {
            available: true,
            mic_active: false,
            active_playback_apps: vec!["Spotify".into()],
            bluez_codec: None,
        };
        let first = auto.evaluate(&snap, NoiseMode::AdaptiveAnc, false, true, &rules);
        assert_eq!(
            first,
            vec![PipeWireAction::SetEqPreset {
                preset: "Bass Boost".into(),
                reason: "App profile: spotify".into(),
            }]
        );
        let second = auto.evaluate(&snap, NoiseMode::AdaptiveAnc, false, true, &rules);
        assert!(second.is_empty());
    }

    #[test]
    fn prefers_target_mac_bluez_sink_codec() {
        let json = r#"[
          {
            "type": "PipeWire:Interface:Node",
            "info": {
              "state": "running",
              "props": {
                "media.class": "Audio/Sink",
                "api.bluez5.address": "11:22:33:44:55:66",
                "api.bluez5.codec": "sbc"
              }
            }
          },
          {
            "type": "PipeWire:Interface:Node",
            "info": {
              "state": "suspended",
              "props": {
                "media.class": "Audio/Sink",
                "api.bluez5.address": "AA:BB:CC:DD:EE:FF",
                "api.bluez5.codec": "aptx_adaptive"
              }
            }
          }
        ]"#;
        let fallback = parse_pw_dump(json);
        assert_eq!(fallback.bluez_codec.as_deref(), Some("sbc"));

        let targeted = parse_pw_dump_for_mac(json, Some("aa:bb:cc:dd:ee:ff"));
        assert_eq!(targeted.bluez_codec.as_deref(), Some("aptx_adaptive"));
        assert_eq!(targeted.formatted_codec().as_deref(), Some("aptX Adaptive"));
    }

    #[test]
    fn automator_restores_mode_and_eq_when_app_profile_ends() {
        let rules = default_app_profiles();
        let mut auto = PipeWireAutomator::default();

        let active = PipeWireSnapshot {
            available: true,
            active_playback_apps: vec!["Discord".into()],
            ..Default::default()
        };
        let entered = auto.evaluate_with_eq(
            &active,
            NoiseMode::AdaptiveAnc,
            Some("Neutral"),
            false,
            true,
            &rules,
        );
        assert_eq!(entered.len(), 2);

        let idle = PipeWireSnapshot {
            available: true,
            ..Default::default()
        };
        let exited = auto.evaluate_with_eq(
            &idle,
            NoiseMode::Transparency,
            Some("Podcast"),
            false,
            true,
            &rules,
        );
        assert_eq!(
            exited,
            vec![
                PipeWireAction::SetNoiseMode {
                    mode: NoiseMode::AdaptiveAnc,
                    reason: "App profile ended — restored mode".into(),
                },
                PipeWireAction::SetEqPreset {
                    preset: "Neutral".into(),
                    reason: "App profile ended — restored EQ".into(),
                },
            ]
        );
    }
}
