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

/// Metadata for an audio output sink exposed by PipeWire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSinkInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub mac: Option<String>,
}

/// Snapshot of relevant live PipeWire audio graph state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipeWireSnapshot {
    pub active_playback_apps: Vec<String>,
    pub mic_active: bool,
    pub bluez_codec: Option<String>,
    pub default_sink_name: Option<String>,
    pub sinks: Vec<AudioSinkInfo>,
    pub available: bool,
}

impl PipeWireSnapshot {
    /// Finds the Audio/Sink node corresponding to a Bluetooth MAC address, if present.
    pub fn find_sink_for_mac(&self, mac: &str) -> Option<&AudioSinkInfo> {
        let mac_norm = mac.trim().to_ascii_uppercase();
        if mac_norm.is_empty() {
            return None;
        }
        let mac_underscore = mac_norm.replace(':', "_");
        self.sinks.iter().find(|sink| {
            sink.mac.as_deref() == Some(mac_norm.as_str())
                || sink.name.to_ascii_uppercase().contains(&mac_underscore)
        })
    }

    /// Finds the connected Sennheiser Bluetooth sink either by MAC address or by
    /// matching known Sennheiser model names on `bluez_output.*` sinks.
    pub fn find_sennheiser_sink(&self, target_mac: Option<&str>) -> Option<&AudioSinkInfo> {
        if let Some(mac) = target_mac
            && let Some(sink) = self.find_sink_for_mac(mac)
        {
            return Some(sink);
        }
        self.sinks.iter().find(|sink| {
            let is_bt = sink.mac.is_some()
                || sink.name.to_ascii_lowercase().starts_with("bluez_output.");
            is_bt && crate::transport::rfcomm::is_sennheiser_name(&sink.description)
        })
    }

    /// Returns `Some(true)` if the MAC's sink is the current default output,
    /// `Some(false)` if another sink is default, or `None` if not yet resolvable.
    pub fn is_mac_default_sink(&self, mac: &str) -> Option<bool> {
        let sink = self.find_sink_for_mac(mac)?;
        let default = self.default_sink_name.as_deref()?;
        Some(sink.name == default)
    }

    /// Human-readable description of the current default audio sink, if known.
    pub fn default_sink_description(&self) -> Option<&str> {
        let default = self.default_sink_name.as_deref()?;
        self.sinks
            .iter()
            .find(|s| s.name == default)
            .map(|s| s.description.as_str())
            .or(Some(default))
    }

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
    let mut snap = parse_pw_dump_for_mac(text, target_mac);
    if snap.available && snap.default_sink_name.is_none() {
        snap.default_sink_name = query_default_sink_pactl();
    }
    snap
}

fn query_default_sink_pactl() -> Option<String> {
    let output = Command::new("pactl").arg("get-default-sink").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let name = std::str::from_utf8(&output.stdout).ok()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Switches the system default audio output sink using `wpctl` with `pactl` fallback.
pub fn set_default_audio_sink(sink_id: u32, sink_name: &str) -> Result<(), String> {
    if sink_id > 0
        && let Ok(status) = Command::new("wpctl")
            .args(["set-default", &sink_id.to_string()])
            .status()
        && status.success()
    {
        return Ok(());
    }

    if !sink_name.is_empty() {
        let status = Command::new("pactl")
            .args(["set-default-sink", sink_name])
            .status()
            .map_err(|e| format!("Failed to run pactl: {e}"))?;
        if status.success() {
            return Ok(());
        }
        return Err(format!("pactl set-default-sink exited with {status}"));
    }

    Err("Could not switch default audio output sink".into())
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
        if obj_type == "PipeWire:Interface:Metadata" {
            let meta_name = item
                .get("props")
                .and_then(|p| p.get("metadata.name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if meta_name == "default"
                && let Some(entries) = item.get("metadata").and_then(Value::as_array)
            {
                for entry in entries {
                    if entry.get("key").and_then(Value::as_str) == Some("default.audio.sink")
                        && let Some(name) = extract_default_sink_name(entry.get("value"))
                    {
                        snap.default_sink_name = Some(name);
                    }
                }
            }
            continue;
        }
        if obj_type != "PipeWire:Interface:Node" {
            continue;
        }
        let node_id = item.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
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

        if media_class == "Audio/Sink" {
            let sink_mac = props
                .get("api.bluez5.address")
                .and_then(Value::as_str)
                .map(|m| m.trim().to_ascii_uppercase());
            if let Some(node_name) = props.get("node.name").and_then(Value::as_str) {
                let description = props
                    .get("node.description")
                    .or_else(|| props.get("node.nick"))
                    .and_then(Value::as_str)
                    .unwrap_or(node_name)
                    .to_string();
                snap.sinks.push(AudioSinkInfo {
                    id: node_id,
                    name: node_name.to_string(),
                    description,
                    mac: sink_mac.clone(),
                });
            }

            // Capture active Bluetooth sink codec, preferring the connected headset MAC if known.
            if let Some(codec) = props.get("api.bluez5.codec").and_then(Value::as_str)
                && !codec.is_empty()
            {
                let is_target = target_mac_norm.is_some() && sink_mac == target_mac_norm;
                if is_target {
                    snap.bluez_codec = Some(codec.to_string());
                    matched_target_sink = true;
                } else if !matched_target_sink && (state == "running" || snap.bluez_codec.is_none())
                {
                    snap.bluez_codec = Some(codec.to_string());
                }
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

fn extract_default_sink_name(value: Option<&Value>) -> Option<String> {
    let val = value?;
    if let Some(name) = val.get("name").and_then(Value::as_str) {
        return Some(name.to_string());
    }
    if let Some(raw) = val.as_str()
        && let Ok(parsed) = serde_json::from_str::<Value>(raw)
        && let Some(name) = parsed.get("name").and_then(Value::as_str)
    {
        return Some(name.to_string());
    }
    None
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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

    #[test]
    fn detects_default_audio_sink_and_matches_bluetooth_mac() {
        let json = r#"[
          {
            "type": "PipeWire:Interface:Metadata",
            "props": { "metadata.name": "default" },
            "metadata": [
              {
                "key": "default.audio.sink",
                "value": { "name": "alsa_output.pci-0000_00_1f.3.analog-stereo" }
              }
            ]
          },
          {
            "id": 42,
            "type": "PipeWire:Interface:Node",
            "info": {
              "state": "running",
              "props": {
                "media.class": "Audio/Sink",
                "node.name": "alsa_output.pci-0000_00_1f.3.analog-stereo",
                "node.description": "Built-in Audio"
              }
            }
          },
          {
            "id": 77,
            "type": "PipeWire:Interface:Node",
            "info": {
              "state": "suspended",
              "props": {
                "media.class": "Audio/Sink",
                "node.name": "bluez_output.AA_BB_CC_DD_EE_FF.1",
                "node.description": "MOMENTUM 4",
                "api.bluez5.address": "AA:BB:CC:DD:EE:FF",
                "api.bluez5.codec": "aptx_adaptive"
              }
            }
          }
        ]"#;

        let snap = parse_pw_dump_for_mac(json, Some("aa:bb:cc:dd:ee:ff"));
        assert_eq!(
            snap.default_sink_name.as_deref(),
            Some("alsa_output.pci-0000_00_1f.3.analog-stereo")
        );
        assert_eq!(snap.default_sink_description(), Some("Built-in Audio"));
        assert_eq!(snap.is_mac_default_sink("aa:bb:cc:dd:ee:ff"), Some(false));
        let bt_sink = snap.find_sink_for_mac("aa:bb:cc:dd:ee:ff").unwrap();
        assert_eq!(bt_sink.id, 77);
        assert_eq!(bt_sink.name, "bluez_output.AA_BB_CC_DD_EE_FF.1");
        assert_eq!(snap.find_sennheiser_sink(None).map(|s| s.id), Some(77));
        assert_eq!(snap.is_mac_default_sink("11:22:33:44:55:66"), None);
    }
}
