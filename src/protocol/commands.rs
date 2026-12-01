use serde::{Deserialize, Serialize};

use super::gaia::ProtocolError;

// ---- Core / Identity / Versions ----
pub const CMD_REGISTER_NOTIFICATION: u16 = 0x0007;
pub const CMD_GET_FIRMWARE_VERSION: u16 = 0x1201;
pub const CMD_GET_MODEL_ID: u16 = 0x1206;
pub const CMD_SET_LOCAL_NAME: u16 = 0x2801;
pub const CMD_GET_LOCAL_NAME: u16 = 0x2802;

// ---- Device / On-Head ----
pub const CMD_SET_ON_HEAD_DETECTION: u16 = 0x0400;
pub const CMD_GET_ON_HEAD_DETECTION: u16 = 0x0401;

// ---- Battery / Power ----
pub const CMD_SET_AUTO_POWER_OFF: u16 = 0x0600;
pub const CMD_GET_AUTO_POWER_OFF: u16 = 0x0601;
pub const CMD_GET_CHARGING_STATE: u16 = 0x0602;
pub const CMD_GET_BATTERY_LEVEL: u16 = 0x0603;
/// Battery protection (80% charge cap) — MOMENTUM 5 / MTW 5+ only! Never send on M4.
pub const CMD_SET_BATTERY_PROTECTION: u16 = 0x060A;
pub const CMD_GET_BATTERY_PROTECTION: u16 = 0x060B;

// ---- Generic Audio ----
pub const CMD_GET_CODEC: u16 = 0x0800;
pub const CMD_SET_AUDIO_PROMPT_MODE: u16 = 0x0801;
pub const CMD_GET_AUDIO_PROMPT_MODE: u16 = 0x0802;
pub const CMD_SET_SOUND_MODE: u16 = 0x0803;
pub const CMD_GET_SOUND_MODE: u16 = 0x0804;
pub const CMD_SET_SIDETONE: u16 = 0x0805;
pub const CMD_GET_SIDETONE: u16 = 0x0806;
pub const CMD_SET_AUTO_ANSWER: u16 = 0x080A;
pub const CMD_GET_AUTO_ANSWER: u16 = 0x080B;
pub const CMD_SET_SMART_PAUSE: u16 = 0x080C;
pub const CMD_GET_SMART_PAUSE: u16 = 0x080D;
pub const CMD_SET_COMFORT_CALL: u16 = 0x0814;
pub const CMD_GET_COMFORT_CALL: u16 = 0x0815;

// ---- User Equalizer (Feature 8) ----
pub const CMD_GET_EQ_CONFIG: u16 = 0x1000;
pub const CMD_SET_EQ_BAND: u16 = 0x1001;
pub const CMD_GET_EQ_BAND: u16 = 0x1002;
pub const CMD_GET_EQ_ALL_GAINS: u16 = 0x1003;
pub const CMD_SET_BASS_BOOST: u16 = 0x1008;
pub const CMD_GET_BASS_BOOST: u16 = 0x1009;
pub const CMD_GET_EQ_BAND_FREQ: u16 = 0x100B;

// ---- Multipoint / Device Management (Feature 10) ----
pub const CMD_GET_PAIRED_DEVICE_COUNT: u16 = 0x1400;
pub const CMD_GET_PAIRED_DEVICE_INFO: u16 = 0x1401;
pub const CMD_CONNECT_PAIRED_DEVICE: u16 = 0x1402;
pub const CMD_GET_PAIRED_DEVICE_STATUS: u16 = 0x1404;

// ---- MMI / Touch Controls (Feature 11) ----
/// Note: 0 = enabled, 1 = disabled (inverted "touch lock" flag).
pub const CMD_SET_TOUCH_LOCK: u16 = 0x1606;
pub const CMD_GET_TOUCH_LOCK: u16 = 0x1607;

// ---- Transparent Hearing (Feature 12) ----
pub const CMD_SET_TRANSPARENCY_PAUSE: u16 = 0x1800;
pub const CMD_GET_TRANSPARENCY_PAUSE: u16 = 0x1801;
/// Separate Transparency Level (0..=100) — MOMENTUM 5 / MTW 4 / MTW 5.
pub const CMD_SET_TRANSPARENCY_LEVEL: u16 = 0x1802;
pub const CMD_GET_TRANSPARENCY_LEVEL: u16 = 0x1803;
pub const CMD_SET_TRANSPARENCY_STATUS: u16 = 0x1804;
pub const CMD_GET_TRANSPARENCY_STATUS: u16 = 0x1805;

// ---- ANC (Feature 13) ----
pub const CMD_SET_ANC_MODE: u16 = 0x1A00;
pub const CMD_GET_ANC_MODES: u16 = 0x1A01;
pub const CMD_SET_ANC_LEVEL: u16 = 0x1A02;
pub const CMD_GET_ANC_LEVEL: u16 = 0x1A03;
pub const CMD_SET_ANC_ENABLED: u16 = 0x1A04;
pub const CMD_GET_ANC_ENABLED: u16 = 0x1A05;

// ---- Spatial / Immersive Audio (MOMENTUM 5 & compatible) ----
pub const CMD_SET_HEAD_TRACKING: u16 = 0x3602;
pub const CMD_GET_HEAD_TRACKING: u16 = 0x3603;
pub const CMD_SET_IMMERSIVE_AUDIO: u16 = 0x3604;
pub const CMD_GET_IMMERSIVE_AUDIO: u16 = 0x3605;

pub const ANC_MODE_ID_ANTI_WIND: u8 = 1;
pub const ANC_MODE_ID_COMFORT: u8 = 2;
pub const ANC_MODE_ID_ADAPTIVE: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FirmwareVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl std::fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AntiWindMode {
    Off = 0,
    Maximum = 1,
    Automatic = 2,
}

impl AntiWindMode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Off),
            1 => Some(Self::Maximum),
            2 => Some(Self::Automatic),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Maximum => "Max",
            Self::Automatic => "Auto",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AncModeTable {
    pub anti_wind: Option<AntiWindMode>,
    pub comfort: Option<u8>,
    pub adaptive: Option<bool>,
    pub pairs: Vec<(u8, u8)>,
}

impl Default for AncModeTable {
    fn default() -> Self {
        Self {
            anti_wind: Some(AntiWindMode::Off),
            comfort: Some(0),
            adaptive: Some(true),
            pairs: vec![
                (ANC_MODE_ID_ANTI_WIND, 0),
                (ANC_MODE_ID_COMFORT, 0),
                (ANC_MODE_ID_ADAPTIVE, 1),
            ],
        }
    }
}

impl AncModeTable {
    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        if payload.len() < 2 || !payload.len().is_multiple_of(2) {
            return Err(ProtocolError::InvalidPayload {
                context: "ANC mode table",
                detail: format!("expected even byte count >= 2, got {}", payload.len()),
            });
        }
        let mut pairs = Vec::with_capacity(payload.len() / 2);
        let mut anti_wind = None;
        let mut comfort = None;
        let mut adaptive = None;

        for chunk in payload.chunks_exact(2) {
            let (id, val) = (chunk[0], chunk[1]);
            pairs.push((id, val));
            match id {
                ANC_MODE_ID_ANTI_WIND => anti_wind = AntiWindMode::from_byte(val),
                ANC_MODE_ID_COMFORT => comfort = Some(val),
                ANC_MODE_ID_ADAPTIVE => adaptive = Some(val != 0),
                _ => {}
            }
        }

        Ok(Self {
            anti_wind,
            comfort,
            adaptive,
            pairs,
        })
    }

    /// Encodes the full read-modify-write table with `mode_id` updated to `value`.
    pub fn encode_updated(&self, mode_id: u8, value: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pairs.len() * 2 + 2);
        let mut replaced = false;
        for &(id, old) in &self.pairs {
            out.push(id);
            if id == mode_id {
                out.push(value);
                replaced = true;
            } else {
                out.push(old);
            }
        }
        if !replaced {
            out.push(mode_id);
            out.push(value);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundMode {
    Off = 0,
    Equalizer = 1,
    Podcast = 2,
    SoundPersonalization = 3,
}

impl SoundMode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Off),
            1 => Some(Self::Equalizer),
            2 => Some(Self::Podcast),
            3 => Some(Self::SoundPersonalization),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Equalizer => "Equalizer",
            Self::Podcast => "Podcast",
            Self::SoundPersonalization => "Personalized",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioPromptMode {
    Off = 0,
    TonesOnly = 1,
    TonesAndVoice = 2,
}

impl AudioPromptMode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Off),
            1 => Some(Self::TonesOnly),
            2 => Some(Self::TonesAndVoice),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::TonesOnly => "Tones Only",
            Self::TonesAndVoice => "Tones & Voice",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BluetoothCodec {
    Sbc,
    Aac,
    AptX,
    AptXLowLatency,
    Mp3,
    AptXHd,
    FastStream,
    Lhdc,
    AptXAdaptive,
    AptXLossless,
    Lc3,
    None,
    Unknown(u8),
}

impl BluetoothCodec {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => Self::Sbc,
            1 => Self::Aac,
            2 => Self::AptX,
            3 => Self::AptXLowLatency,
            4 => Self::Mp3,
            5 => Self::AptXHd,
            6 => Self::FastStream,
            7 => Self::Lhdc,
            8 => Self::AptXAdaptive,
            9 => Self::AptXLossless,
            10 => Self::Lc3,
            255 => Self::None,
            other => Self::Unknown(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sbc => "SBC",
            Self::Aac => "AAC",
            Self::AptX => "aptX",
            Self::AptXLowLatency => "aptX LL",
            Self::Mp3 => "MP3",
            Self::AptXHd => "aptX HD",
            Self::FastStream => "FastStream",
            Self::Lhdc => "LHDC",
            Self::AptXAdaptive => "aptX Adaptive",
            Self::AptXLossless => "aptX Lossless",
            Self::Lc3 => "LC3",
            Self::None => "Idle",
            Self::Unknown(_) => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqConfig {
    pub band_count: usize,
    pub min_gain_db: f32,
    pub max_gain_db: f32,
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            band_count: 5,
            min_gain_db: -6.0,
            max_gain_db: 6.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPeer {
    pub index: u8,
    pub name: String,
    pub connected: bool,
}

// ---- Decoders / Encoders ----

pub fn decode_firmware_version(payload: &[u8]) -> Result<FirmwareVersion, ProtocolError> {
    if payload.len() != 6 {
        return Err(ProtocolError::InvalidPayload {
            context: "firmware version",
            detail: format!("expected 6 bytes, got {}", payload.len()),
        });
    }
    Ok(FirmwareVersion {
        major: u16::from_be_bytes([payload[0], payload[1]]),
        minor: u16::from_be_bytes([payload[2], payload[3]]),
        patch: u16::from_be_bytes([payload[4], payload[5]]),
    })
}

pub fn decode_c_string(payload: &[u8]) -> String {
    let end = payload
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(payload.len());
    String::from_utf8_lossy(&payload[..end]).trim().to_string()
}

pub fn decode_bool(payload: &[u8], context: &'static str) -> Result<bool, ProtocolError> {
    match payload {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(ProtocolError::InvalidPayload {
            context,
            detail: format!("expected [0|1], got {payload:02X?}"),
        }),
    }
}

pub fn decode_eq_config(payload: &[u8]) -> Result<EqConfig, ProtocolError> {
    if payload.len() < 3 || payload[0] == 0 || payload[0] > 16 {
        return Err(ProtocolError::InvalidPayload {
            context: "EQ config",
            detail: format!("unexpected payload {payload:02X?}"),
        });
    }
    let min_raw = payload[1] as i8;
    let max_raw = payload[2] as i8;
    if min_raw >= max_raw {
        return Err(ProtocolError::InvalidPayload {
            context: "EQ config",
            detail: format!("min ({min_raw}) >= max ({max_raw})"),
        });
    }
    Ok(EqConfig {
        band_count: payload[0] as usize,
        min_gain_db: f32::from(min_raw) / 10.0,
        max_gain_db: f32::from(max_raw) / 10.0,
    })
}

pub fn decode_eq_gains(payload: &[u8]) -> Vec<f32> {
    payload
        .iter()
        .map(|&b| f32::from(b as i8) / 10.0)
        .collect()
}

pub fn encode_eq_band_gain(band: usize, gain_db: f32) -> [u8; 2] {
    let tenths = (gain_db * 10.0).round().clamp(-128.0, 127.0) as i8;
    [band as u8, tenths as u8]
}

pub fn decode_auto_power_off(payload: &[u8]) -> Result<u16, ProtocolError> {
    if payload.len() == 3 {
        Ok(u16::from_be_bytes([payload[1], payload[2]]))
    } else if payload.len() == 2 {
        Ok(u16::from_be_bytes([payload[0], payload[1]]))
    } else {
        Err(ProtocolError::InvalidPayload {
            context: "auto power off",
            detail: format!("expected 2 or 3 bytes, got {}", payload.len()),
        })
    }
}

pub fn encode_auto_power_off(seconds: u16) -> [u8; 3] {
    let [hi, lo] = seconds.to_be_bytes();
    [0x00, hi, lo]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_gain_encoding_matches_protocol_spec() {
        // Rock preset: [0, 2.0, 2.5, 1.5, -2.0] -> [0, 20, 25, 15, -20]
        assert_eq!(encode_eq_band_gain(0, 0.0), [0, 0]);
        assert_eq!(encode_eq_band_gain(1, 2.0), [1, 20]);
        assert_eq!(encode_eq_band_gain(2, 2.5), [2, 25]);
        assert_eq!(encode_eq_band_gain(4, -2.0), [4, (-20i8) as u8]);

        let raw = [0u8, 20, 25, 15, (-20i8) as u8];
        assert_eq!(decode_eq_gains(&raw), vec![0.0, 2.0, 2.5, 1.5, -2.0]);
    }

    #[test]
    fn anc_mode_table_read_modify_write() {
        let table = AncModeTable::decode(&[1, 2, 2, 0, 3, 1]).unwrap();
        assert_eq!(table.anti_wind, Some(AntiWindMode::Automatic));
        assert_eq!(table.comfort, Some(0));
        assert_eq!(table.adaptive, Some(true));

        let updated = table.encode_updated(ANC_MODE_ID_ADAPTIVE, 0);
        assert_eq!(updated, vec![1, 2, 2, 0, 3, 0]);
    }
}
