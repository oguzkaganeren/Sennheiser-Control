use crate::protocol::commands::*;
use crate::protocol::gaia::{GaiaFrame, ProtocolError, VENDOR_SENNHEISER, is_blocked_command};
use crate::protocol::models::DeviceModel;

use super::{GaiaTransport, TransportError};

/// In-memory GAIA v3 headset simulator supporting MOMENTUM 5, MTW 5, MOMENTUM 4, and ACCENTUM Plus.
/// Allows testing every UI control and protocol encoder/decoder without physical hardware attached.
pub struct SimulatedTransport {
    model: DeviceModel,
    model_id: String,
    local_name: String,
    firmware: FirmwareVersion,
    battery: u8,
    charging: bool,
    codec: u8,
    anc_enabled: bool,
    anc_level: u8,
    anc_modes: AncModeTable,
    transparency_enabled: bool,
    transparency_level: u8,
    transparency_pause: bool,
    eq_gains: Vec<i8>,
    bass_boost: bool,
    sound_mode: u8,
    immersive_audio: bool,
    head_tracking: bool,
    battery_protection: bool,
    sidetone: u8,
    on_head_detection: bool,
    smart_pause: bool,
    auto_answer: bool,
    comfort_call: bool,
    touch_locked: bool,
    auto_power_off_sec: u16,
    audio_prompt_mode: u8,
    paired_devices: Vec<(String, bool)>,
}

impl SimulatedTransport {
    pub fn for_model(model: DeviceModel) -> Self {
        match model {
            DeviceModel::Momentum5 => Self {
                model,
                model_id: "M5AEBT Black".into(),
                local_name: "MOMENTUM 5".into(),
                firmware: FirmwareVersion { major: 6, minor: 21, patch: 5 },
                battery: 84,
                charging: false,
                codec: 8, // aptX Adaptive
                anc_enabled: true,
                anc_level: 15,
                anc_modes: AncModeTable {
                    anti_wind: Some(AntiWindMode::Off),
                    comfort: Some(0),
                    adaptive: Some(true),
                    pairs: vec![(1, 0), (2, 0), (3, 1)],
                },
                transparency_enabled: false,
                transparency_level: 65,
                transparency_pause: true,
                eq_gains: vec![15, 0, 5, 10, 20],
                bass_boost: false,
                sound_mode: SoundMode::Equalizer as u8,
                immersive_audio: true,
                head_tracking: false,
                battery_protection: true,
                sidetone: 2,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: false,
                comfort_call: true,
                touch_locked: false,
                auto_power_off_sec: 1800,
                audio_prompt_mode: AudioPromptMode::TonesAndVoice as u8,
                paired_devices: vec![
                    ("Arch Linux Workstation".into(), true),
                    ("Pixel 9 Pro".into(), true),
                    ("iPad Air".into(), false),
                ],
            },
            DeviceModel::MomentumTrueWireless5 => Self {
                model,
                model_id: "MTW5 Graphite".into(),
                local_name: "MOMENTUM TW 5".into(),
                firmware: FirmwareVersion { major: 5, minor: 14, patch: 2 },
                battery: 92,
                charging: false,
                codec: 9, // aptX Lossless
                anc_enabled: true,
                anc_level: 10,
                anc_modes: AncModeTable {
                    anti_wind: Some(AntiWindMode::Automatic),
                    comfort: Some(0),
                    adaptive: Some(true),
                    pairs: vec![(1, 2), (2, 0), (3, 1)],
                },
                transparency_enabled: false,
                transparency_level: 75,
                transparency_pause: true,
                eq_gains: vec![20, 5, 0, 15, 10],
                bass_boost: true,
                sound_mode: SoundMode::Equalizer as u8,
                immersive_audio: false,
                head_tracking: false,
                battery_protection: true,
                sidetone: 1,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: true,
                comfort_call: true,
                touch_locked: false,
                auto_power_off_sec: 900,
                audio_prompt_mode: AudioPromptMode::TonesOnly as u8,
                paired_devices: vec![
                    ("Arch Linux Workstation".into(), true),
                    ("Pixel 9 Pro".into(), false),
                ],
            },
            DeviceModel::Momentum4 => Self {
                model,
                model_id: "M4AEBT Black".into(),
                local_name: "MOMENTUM 4".into(),
                firmware: FirmwareVersion { major: 3, minor: 38, patch: 3 },
                battery: 70,
                charging: false,
                codec: 5, // aptX HD
                anc_enabled: true,
                anc_level: 0,
                anc_modes: AncModeTable {
                    anti_wind: Some(AntiWindMode::Automatic),
                    comfort: Some(0),
                    adaptive: Some(true),
                    pairs: vec![(1, 2), (2, 0), (3, 1)],
                },
                transparency_enabled: false,
                transparency_level: 0,
                transparency_pause: false,
                eq_gains: vec![0, 20, 25, 15, -20], // Rock
                bass_boost: false,
                sound_mode: SoundMode::Equalizer as u8,
                immersive_audio: false,
                head_tracking: false,
                battery_protection: false,
                sidetone: 0,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: false,
                comfort_call: true,
                touch_locked: false,
                auto_power_off_sec: 3600,
                audio_prompt_mode: AudioPromptMode::TonesAndVoice as u8,
                paired_devices: vec![
                    ("Arch Linux Workstation".into(), true),
                    ("Phone".into(), true),
                ],
            },
            _ => Self {
                model: DeviceModel::AccentumPlus,
                model_id: "ACCENTUM Plus".into(),
                local_name: "ACCENTUM Plus".into(),
                firmware: FirmwareVersion { major: 3, minor: 12, patch: 0 },
                battery: 65,
                charging: true,
                codec: 5,
                anc_enabled: true,
                anc_level: 20,
                anc_modes: AncModeTable {
                    anti_wind: Some(AntiWindMode::Off),
                    comfort: Some(0),
                    adaptive: Some(false),
                    pairs: vec![(1, 0), (2, 0), (3, 0)],
                },
                transparency_enabled: false,
                transparency_level: 50,
                transparency_pause: false,
                eq_gains: vec![0, 0, 0, 0, 0],
                bass_boost: false,
                sound_mode: SoundMode::Equalizer as u8,
                immersive_audio: false,
                head_tracking: false,
                battery_protection: false,
                sidetone: 1,
                on_head_detection: true,
                smart_pause: true,
                auto_answer: false,
                comfort_call: false,
                touch_locked: false,
                auto_power_off_sec: 1800,
                audio_prompt_mode: AudioPromptMode::TonesOnly as u8,
                paired_devices: vec![("Arch Linux Workstation".into(), true)],
            },
        }
    }

    fn ok(&self, command: u16, payload: Vec<u8>) -> Result<GaiaFrame, TransportError> {
        Ok(GaiaFrame {
            vendor: VENDOR_SENNHEISER,
            command: command | 0x0100,
            payload,
        })
    }

    fn reject(&self, command: u16, code: u8) -> Result<GaiaFrame, TransportError> {
        Err(TransportError::Protocol(ProtocolError::DeviceRejected {
            cmd: command,
            code: Some(code),
        }))
    }
}

impl GaiaTransport for SimulatedTransport {
    fn exchange(
        &mut self,
        vendor: u16,
        command: u16,
        payload: &[u8],
    ) -> Result<GaiaFrame, TransportError> {
        if is_blocked_command(vendor, command) {
            return Err(TransportError::Protocol(ProtocolError::BlockedCommand(
                vendor, command,
            )));
        }
        if vendor != VENDOR_SENNHEISER {
            return self.reject(command, 0x01);
        }

        match command {
            CMD_GET_MODEL_ID => self.ok(command, self.model_id.as_bytes().to_vec()),
            CMD_GET_FIRMWARE_VERSION => {
                let mut out = Vec::with_capacity(6);
                out.extend_from_slice(&self.firmware.major.to_be_bytes());
                out.extend_from_slice(&self.firmware.minor.to_be_bytes());
                out.extend_from_slice(&self.firmware.patch.to_be_bytes());
                self.ok(command, out)
            }
            CMD_GET_LOCAL_NAME => self.ok(command, self.local_name.as_bytes().to_vec()),
            CMD_SET_LOCAL_NAME => {
                self.local_name = decode_c_string(payload);
                self.ok(command, vec![])
            }
            CMD_GET_BATTERY_LEVEL => self.ok(command, vec![self.battery]),
            CMD_GET_CHARGING_STATE => self.ok(command, vec![u8::from(self.charging)]),
            CMD_GET_CODEC => self.ok(command, vec![self.codec]),

            // ANC & Transparency
            CMD_GET_ANC_ENABLED => self.ok(command, vec![u8::from(self.anc_enabled)]),
            CMD_SET_ANC_ENABLED => {
                self.anc_enabled = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_ANC_LEVEL => self.ok(command, vec![self.anc_level]),
            CMD_SET_ANC_LEVEL => {
                self.anc_level = payload.first().copied().unwrap_or(0).min(100);
                self.ok(command, vec![])
            }
            CMD_GET_ANC_MODES => {
                let mut out = Vec::new();
                for &(id, val) in &self.anc_modes.pairs {
                    out.push(id);
                    out.push(val);
                }
                self.ok(command, out)
            }
            CMD_SET_ANC_MODE => {
                if let Ok(tbl) = AncModeTable::decode(payload) {
                    self.anc_modes = tbl;
                    self.ok(command, vec![])
                } else {
                    self.reject(command, 0x05)
                }
            }
            CMD_GET_TRANSPARENCY_STATUS => {
                self.ok(command, vec![u8::from(self.transparency_enabled)])
            }
            CMD_SET_TRANSPARENCY_STATUS => {
                self.transparency_enabled = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_TRANSPARENCY_LEVEL => {
                if matches!(self.model, DeviceModel::Momentum4) {
                    self.reject(command, 0x01)
                } else {
                    self.ok(command, vec![self.transparency_level])
                }
            }
            CMD_SET_TRANSPARENCY_LEVEL => {
                if matches!(self.model, DeviceModel::Momentum4) {
                    self.reject(command, 0x01)
                } else {
                    self.transparency_level = payload.first().copied().unwrap_or(0).min(100);
                    self.ok(command, vec![])
                }
            }
            CMD_GET_TRANSPARENCY_PAUSE => {
                self.ok(command, vec![u8::from(self.transparency_pause)])
            }
            CMD_SET_TRANSPARENCY_PAUSE => {
                self.transparency_pause = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }

            // Equalizer & Sound
            CMD_GET_EQ_CONFIG => self.ok(
                command,
                vec![self.eq_gains.len() as u8, (-60i8) as u8, 60u8],
            ),
            CMD_GET_EQ_ALL_GAINS => {
                if payload.is_empty() {
                    self.reject(command, 0x05)
                } else {
                    self.ok(command, self.eq_gains.iter().map(|&g| g as u8).collect())
                }
            }
            CMD_SET_EQ_BAND => {
                if payload.len() != 2 {
                    return self.reject(command, 0x05);
                }
                let idx = payload[0] as usize;
                if idx >= self.eq_gains.len() {
                    return self.reject(command, 0x83);
                }
                self.eq_gains[idx] = (payload[1] as i8).clamp(-60, 60);
                self.ok(command, vec![])
            }
            CMD_GET_EQ_BAND => {
                let idx = payload.first().copied().unwrap_or(99) as usize;
                if idx >= self.eq_gains.len() {
                    self.reject(command, 0x83)
                } else {
                    self.ok(command, vec![idx as u8, self.eq_gains[idx] as u8])
                }
            }
            CMD_GET_BASS_BOOST => self.ok(command, vec![u8::from(self.bass_boost)]),
            CMD_SET_BASS_BOOST => {
                self.bass_boost = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_SOUND_MODE => self.ok(command, vec![0x00, self.sound_mode]),
            CMD_SET_SOUND_MODE => {
                if payload.len() == 2 {
                    self.sound_mode = payload[1];
                    self.ok(command, vec![])
                } else {
                    self.reject(command, 0x05)
                }
            }

            // Spatial Audio (M5 / MTW5)
            CMD_GET_IMMERSIVE_AUDIO => {
                if matches!(self.model, DeviceModel::Momentum5 | DeviceModel::MomentumTrueWireless5)
                {
                    self.ok(command, vec![u8::from(self.immersive_audio)])
                } else {
                    self.reject(command, 0x01)
                }
            }
            CMD_SET_IMMERSIVE_AUDIO => {
                self.immersive_audio = payload.first().copied().unwrap_or(0) != 0;
                if !self.immersive_audio {
                    self.head_tracking = false;
                }
                self.ok(command, vec![])
            }
            CMD_GET_HEAD_TRACKING => {
                if matches!(self.model, DeviceModel::Momentum5 | DeviceModel::MomentumTrueWireless5)
                {
                    self.ok(command, vec![u8::from(self.head_tracking)])
                } else {
                    self.reject(command, 0x01)
                }
            }
            CMD_SET_HEAD_TRACKING => {
                self.head_tracking = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }

            // Battery protection & Device Behavior
            CMD_GET_BATTERY_PROTECTION => {
                if matches!(
                    self.model,
                    DeviceModel::Momentum5
                        | DeviceModel::MomentumTrueWireless5
                        | DeviceModel::MomentumTrueWireless4
                ) {
                    self.ok(command, vec![u8::from(self.battery_protection)])
                } else {
                    self.reject(command, 0x01)
                }
            }
            CMD_SET_BATTERY_PROTECTION => {
                self.battery_protection = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_SIDETONE => self.ok(command, vec![self.sidetone]),
            CMD_SET_SIDETONE => {
                self.sidetone = payload.first().copied().unwrap_or(0).min(3);
                self.ok(command, vec![])
            }
            CMD_GET_ON_HEAD_DETECTION => self.ok(command, vec![u8::from(self.on_head_detection)]),
            CMD_SET_ON_HEAD_DETECTION => {
                self.on_head_detection = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_SMART_PAUSE => self.ok(command, vec![u8::from(self.smart_pause)]),
            CMD_SET_SMART_PAUSE => {
                self.smart_pause = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_AUTO_ANSWER => self.ok(command, vec![u8::from(self.auto_answer)]),
            CMD_SET_AUTO_ANSWER => {
                self.auto_answer = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_COMFORT_CALL => self.ok(command, vec![u8::from(self.comfort_call)]),
            CMD_SET_COMFORT_CALL => {
                self.comfort_call = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_TOUCH_LOCK => self.ok(command, vec![u8::from(self.touch_locked)]),
            CMD_SET_TOUCH_LOCK => {
                self.touch_locked = payload.first().copied().unwrap_or(0) != 0;
                self.ok(command, vec![])
            }
            CMD_GET_AUTO_POWER_OFF => {
                let [hi, lo] = self.auto_power_off_sec.to_be_bytes();
                self.ok(command, vec![0x00, hi, lo])
            }
            CMD_SET_AUTO_POWER_OFF => {
                if let Ok(sec) = decode_auto_power_off(payload) {
                    self.auto_power_off_sec = sec;
                    self.ok(command, vec![])
                } else {
                    self.reject(command, 0x05)
                }
            }
            CMD_GET_AUDIO_PROMPT_MODE => self.ok(command, vec![self.audio_prompt_mode]),
            CMD_SET_AUDIO_PROMPT_MODE => {
                self.audio_prompt_mode = payload.first().copied().unwrap_or(0).min(2);
                self.ok(command, vec![])
            }

            // Multipoint
            CMD_GET_PAIRED_DEVICE_COUNT => self.ok(command, vec![self.paired_devices.len() as u8]),
            CMD_GET_PAIRED_DEVICE_INFO => {
                let idx = payload.first().copied().unwrap_or(99) as usize;
                if let Some((name, connected)) = self.paired_devices.get(idx) {
                    let mut out = vec![idx as u8, u8::from(*connected), 0x01];
                    out.extend_from_slice(name.as_bytes());
                    out.push(0);
                    self.ok(command, out)
                } else {
                    self.reject(command, 0x83)
                }
            }
            _ => self.reject(command, 0x01),
        }
    }

    fn description(&self) -> String {
        format!("Simulator ({})", self.model.display_name())
    }

    fn is_simulated(&self) -> bool {
        true
    }
}
