use crate::protocol::commands::*;
use crate::protocol::gaia::{ProtocolError, VENDOR_SENNHEISER};
use crate::protocol::models::{DeviceCapabilities, DeviceModel};
use crate::transport::{GaiaTransport, TransportError};

/// High-level noise-control mode matching Smart Control's modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseMode {
    AdaptiveAnc,
    CustomAnc,
    Transparency,
    Off,
}

impl NoiseMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::AdaptiveAnc => "Adaptive ANC",
            Self::CustomAnc => "Custom ANC",
            Self::Transparency => "Transparency",
            Self::Off => "Off",
        }
    }
}

/// Complete snapshot of a connected Sennheiser headset's state.
#[derive(Debug, Clone)]
pub struct HeadsetState {
    pub connected: bool,
    pub simulated: bool,
    pub transport_info: String,
    pub model: DeviceModel,
    pub model_id: String,
    pub local_name: String,
    pub firmware: Option<FirmwareVersion>,
    pub capabilities: DeviceCapabilities,
    pub battery: Option<u8>,
    pub charging: bool,
    pub codec: BluetoothCodec,

    // Noise control
    pub anc_enabled: bool,
    pub anc_level: u8,
    pub anc_modes: AncModeTable,
    pub transparency_enabled: bool,
    pub transparency_level: u8,
    pub transparency_pause: bool,

    // Equalizer & Sound
    pub eq_config: EqConfig,
    pub eq_labels: Vec<String>,
    pub eq_gains: Vec<f32>,
    pub bass_boost: bool,
    pub sound_mode: SoundMode,

    // Spatial Audio (M5 / MTW5)
    pub immersive_audio: bool,
    pub head_tracking: bool,

    // Device & Behavior
    pub battery_protection: bool,
    pub sidetone: u8,
    pub on_head_detection: bool,
    pub smart_pause: bool,
    pub auto_answer: bool,
    pub comfort_call: bool,
    pub touch_controls_enabled: bool,
    pub auto_power_off_sec: u16,
    pub audio_prompt_mode: AudioPromptMode,

    // Multipoint
    pub paired_peers: Vec<PairedPeer>,
}

impl HeadsetState {
    pub fn disconnected() -> Self {
        let model = DeviceModel::Momentum5;
        let eq_config = EqConfig::default();
        let eq_labels = model.default_eq_band_labels(eq_config.band_count);
        let eq_gains = vec![0.0; eq_config.band_count];
        Self {
            connected: false,
            simulated: false,
            transport_info: "Disconnected".into(),
            model,
            model_id: "No Headset Connected".into(),
            local_name: "Sennheiser Control".into(),
            firmware: None,
            capabilities: DeviceCapabilities::for_model(model, None),
            battery: None,
            charging: false,
            codec: BluetoothCodec::None,
            anc_enabled: true,
            anc_level: 0,
            anc_modes: AncModeTable::default(),
            transparency_enabled: false,
            transparency_level: 50,
            transparency_pause: false,
            eq_config,
            eq_labels,
            eq_gains,
            bass_boost: false,
            sound_mode: SoundMode::Equalizer,
            immersive_audio: false,
            head_tracking: false,
            battery_protection: false,
            sidetone: 0,
            on_head_detection: true,
            smart_pause: true,
            auto_answer: false,
            comfort_call: false,
            touch_controls_enabled: true,
            auto_power_off_sec: 1800,
            audio_prompt_mode: AudioPromptMode::TonesAndVoice,
            paired_peers: Vec::new(),
        }
    }

    pub fn active_noise_mode(&self) -> NoiseMode {
        if self.transparency_enabled {
            NoiseMode::Transparency
        } else if !self.anc_enabled {
            NoiseMode::Off
        } else if self.anc_modes.adaptive == Some(true) {
            NoiseMode::AdaptiveAnc
        } else {
            NoiseMode::CustomAnc
        }
    }
}

/// High-level client wrapping a `GaiaTransport` with safe, model-aware operations.
pub struct HeadsetClient {
    transport: Box<dyn GaiaTransport>,
    detected_model: Option<DeviceModel>,
}

impl HeadsetClient {
    pub fn new(transport: Box<dyn GaiaTransport>) -> Self {
        Self {
            transport,
            detected_model: None,
        }
    }

    fn send(&mut self, cmd: u16, payload: &[u8]) -> Result<Vec<u8>, TransportError> {
        if self.detected_model == Some(DeviceModel::Momentum4)
            && matches!(cmd, CMD_SET_BATTERY_PROTECTION | CMD_GET_BATTERY_PROTECTION)
        {
            let err = TransportError::Protocol(
                crate::protocol::gaia::ProtocolError::BlockedCommand(VENDOR_SENNHEISER, cmd),
            );
            crate::inspector::record(
                crate::inspector::PacketDirection::Blocked,
                VENDOR_SENNHEISER,
                cmd,
                payload,
                Some("Blocked on MOMENTUM 4 for hardware safety".into()),
            );
            return Err(err);
        }

        crate::inspector::record(
            crate::inspector::PacketDirection::Tx,
            VENDOR_SENNHEISER,
            cmd,
            payload,
            None,
        );
        match self.transport.exchange(VENDOR_SENNHEISER, cmd, payload) {
            Ok(frame) => {
                crate::inspector::record(
                    crate::inspector::PacketDirection::Rx,
                    frame.vendor,
                    frame.command,
                    &frame.payload,
                    None,
                );
                Ok(frame.payload)
            }
            Err(err) => {
                let dir = if matches!(
                    err,
                    TransportError::Protocol(crate::protocol::gaia::ProtocolError::BlockedCommand(_, _))
                ) {
                    crate::inspector::PacketDirection::Blocked
                } else {
                    crate::inspector::PacketDirection::Rx
                };
                crate::inspector::record(dir, VENDOR_SENNHEISER, cmd, &[], Some(err.to_string()));
                Err(err)
            }
        }
    }

    /// Reads a complete, hardware-safe snapshot from the headset.
    pub fn read_full_state(&mut self) -> Result<HeadsetState, TransportError> {
        let model_id = self
            .send(CMD_GET_MODEL_ID, &[])
            .map(|p| decode_c_string(&p))
            .unwrap_or_else(|_| "Sennheiser GAIA".into());
        let model = DeviceModel::detect(&model_id);
        self.detected_model = Some(model);

        let firmware = self
            .send(CMD_GET_FIRMWARE_VERSION, &[])
            .ok()
            .and_then(|p| decode_firmware_version(&p).ok());

        let local_name = self
            .send(CMD_GET_LOCAL_NAME, &[])
            .map(|p| decode_c_string(&p))
            .unwrap_or_else(|_| model.display_name().to_string());

        let mut capabilities = DeviceCapabilities::for_model(model, firmware);

        let battery = self
            .send(CMD_GET_BATTERY_LEVEL, &[])
            .ok()
            .and_then(|p| p.first().copied())
            .filter(|&b| b <= 100);

        let charging = self
            .send(CMD_GET_CHARGING_STATE, &[])
            .ok()
            .and_then(|p| p.first().copied())
            .is_some_and(|b| b == 1);

        let codec = self
            .send(CMD_GET_CODEC, &[])
            .ok()
            .and_then(|p| p.first().copied())
            .map(BluetoothCodec::from_byte)
            .unwrap_or(BluetoothCodec::None);

        // Noise control
        let anc_enabled = self
            .send(CMD_GET_ANC_ENABLED, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "anc_enabled").ok())
            .unwrap_or(true);

        let anc_level = self
            .send(CMD_GET_ANC_LEVEL, &[])
            .ok()
            .and_then(|p| p.first().copied())
            .map(|v| v.min(100))
            .unwrap_or(0);

        let anc_modes = self
            .send(CMD_GET_ANC_MODES, &[])
            .ok()
            .and_then(|p| AncModeTable::decode(&p).ok())
            .unwrap_or_default();

        let transparency_enabled = self
            .send(CMD_GET_TRANSPARENCY_STATUS, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "transparency_status").ok())
            .unwrap_or(false);

        let transparency_level = if capabilities.separate_transparency_level {
            match self.send(CMD_GET_TRANSPARENCY_LEVEL, &[]) {
                Ok(p) if !p.is_empty() => p[0].min(100),
                _ => {
                    capabilities.separate_transparency_level = false;
                    anc_level
                }
            }
        } else {
            anc_level
        };

        let transparency_pause = self
            .send(CMD_GET_TRANSPARENCY_PAUSE, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "transparency_pause").ok())
            .unwrap_or(false);

        // Equalizer
        let eq_config = self
            .send(CMD_GET_EQ_CONFIG, &[])
            .ok()
            .and_then(|p| decode_eq_config(&p).ok())
            .unwrap_or_default();

        let eq_labels = self.read_eq_labels(model, eq_config.band_count);

        let mut eq_gains = self
            .send(CMD_GET_EQ_ALL_GAINS, &[0x00])
            .map(|p| decode_eq_gains(&p))
            .unwrap_or_else(|_| vec![0.0; eq_config.band_count]);
        eq_gains.resize(eq_config.band_count, 0.0);

        let bass_boost = if capabilities.bass_boost {
            match self.send(CMD_GET_BASS_BOOST, &[]) {
                Ok(p) => decode_bool(&p, "bass_boost").unwrap_or(false),
                Err(_) => {
                    capabilities.bass_boost = false;
                    false
                }
            }
        } else {
            false
        };

        let sound_mode = self
            .send(CMD_GET_SOUND_MODE, &[])
            .ok()
            .and_then(|p| p.get(1).copied().and_then(SoundMode::from_byte))
            .unwrap_or(SoundMode::Equalizer);

        // Spatial audio (only query if model supports it)
        let immersive_audio = if capabilities.spatial_audio {
            match self.send(CMD_GET_IMMERSIVE_AUDIO, &[]) {
                Ok(p) => decode_bool(&p, "immersive_audio").unwrap_or(false),
                Err(_) => {
                    capabilities.spatial_audio = false;
                    capabilities.head_tracking = false;
                    false
                }
            }
        } else {
            false
        };

        let head_tracking = if capabilities.head_tracking {
            self.send(CMD_GET_HEAD_TRACKING, &[])
                .ok()
                .and_then(|p| decode_bool(&p, "head_tracking").ok())
                .unwrap_or(false)
        } else {
            false
        };

        // Battery protection (strictly gated so 0x060B is NEVER sent to MOMENTUM 4)
        let battery_protection = if capabilities.battery_protection {
            match self.send(CMD_GET_BATTERY_PROTECTION, &[]) {
                Ok(p) => decode_bool(&p, "battery_protection").unwrap_or(false),
                Err(_) => {
                    capabilities.battery_protection = false;
                    false
                }
            }
        } else {
            false
        };

        let sidetone = if capabilities.sidetone {
            match self.send(CMD_GET_SIDETONE, &[]) {
                Ok(p) if !p.is_empty() => p[0],
                _ => {
                    capabilities.sidetone = false;
                    0
                }
            }
        } else {
            0
        };

        let on_head_detection = self
            .send(CMD_GET_ON_HEAD_DETECTION, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "on_head").ok())
            .unwrap_or(true);

        let smart_pause = self
            .send(CMD_GET_SMART_PAUSE, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "smart_pause").ok())
            .unwrap_or(true);

        let auto_answer = self
            .send(CMD_GET_AUTO_ANSWER, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "auto_answer").ok())
            .unwrap_or(false);

        let comfort_call = self
            .send(CMD_GET_COMFORT_CALL, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "comfort_call").ok())
            .unwrap_or(false);

        // Inverted on wire: 0 = enabled, 1 = disabled (locked).
        let touch_controls_enabled = self
            .send(CMD_GET_TOUCH_LOCK, &[])
            .ok()
            .and_then(|p| decode_bool(&p, "touch_lock").ok())
            .map(|locked| !locked)
            .unwrap_or(true);

        let auto_power_off_sec = self
            .send(CMD_GET_AUTO_POWER_OFF, &[0x00])
            .ok()
            .and_then(|p| decode_auto_power_off(&p).ok())
            .unwrap_or(1800);

        let audio_prompt_mode = self
            .send(CMD_GET_AUDIO_PROMPT_MODE, &[])
            .ok()
            .and_then(|p| p.first().copied().and_then(AudioPromptMode::from_byte))
            .unwrap_or(AudioPromptMode::TonesAndVoice);

        let paired_peers = self.read_paired_peers();

        Ok(HeadsetState {
            connected: true,
            simulated: self.transport.is_simulated(),
            transport_info: self.transport.description(),
            model,
            model_id,
            local_name,
            firmware,
            capabilities,
            battery,
            charging,
            codec,
            anc_enabled,
            anc_level,
            anc_modes,
            transparency_enabled,
            transparency_level,
            transparency_pause,
            eq_config,
            eq_labels,
            eq_gains,
            bass_boost,
            sound_mode,
            immersive_audio,
            head_tracking,
            battery_protection,
            sidetone,
            on_head_detection,
            smart_pause,
            auto_answer,
            comfort_call,
            touch_controls_enabled,
            auto_power_off_sec,
            audio_prompt_mode,
            paired_peers,
        })
    }

    fn read_eq_labels(&mut self, model: DeviceModel, band_count: usize) -> Vec<String> {
        // For standard 5-band M4, Smart Control's nominal labels (63Hz..8kHz) are clearer
        // than the parametric centers (90/325/1500/6500/6500 Hz). For other band counts
        // (e.g. 8-band MOMENTUM 5), query real center frequencies via 0x100B.
        if band_count == 5 {
            return model.default_eq_band_labels(5);
        }
        let mut labels = Vec::with_capacity(band_count);
        for band in 0..band_count {
            let label = self
                .send(CMD_GET_EQ_BAND_FREQ, &[band as u8])
                .ok()
                .and_then(|p| {
                    if p.len() >= 3 {
                        Some(u16::from_be_bytes([p[1], p[2]]))
                    } else if p.len() == 2 {
                        Some(u16::from_be_bytes([p[0], p[1]]))
                    } else {
                        None
                    }
                })
                .filter(|&hz| hz > 0)
                .map(|hz| {
                    if hz >= 1000 {
                        if hz % 1000 == 0 {
                            format!("{} kHz", hz / 1000)
                        } else {
                            format!("{:.1} kHz", f32::from(hz) / 1000.0)
                        }
                    } else {
                        format!("{hz} Hz")
                    }
                })
                .unwrap_or_else(|| format!("B{}", band + 1));
            labels.push(label);
        }
        labels
    }

    fn read_paired_peers(&mut self) -> Vec<PairedPeer> {
        let count = self
            .send(CMD_GET_PAIRED_DEVICE_COUNT, &[])
            .ok()
            .and_then(|p| p.first().copied())
            .unwrap_or(0)
            .min(10);

        let mut peers = Vec::new();
        for idx in 0..count {
            if let Ok(payload) = self.send(CMD_GET_PAIRED_DEVICE_INFO, &[idx])
                && payload.len() >= 4
            {
                let connected = payload[1] != 0;
                let name = decode_c_string(&payload[3..]);
                if !name.is_empty() {
                    peers.push(PairedPeer {
                        index: idx,
                        name,
                        connected,
                    });
                }
            }
        }
        peers
    }

    // ---- Write operations ----

    fn set_anc_mode_value(
        &mut self,
        mode_id: u8,
        value: u8,
        current_table: &AncModeTable,
    ) -> Result<(), TransportError> {
        let payload = current_table.encode_updated(mode_id, value);
        match self.send(CMD_SET_ANC_MODE, &payload) {
            Ok(_) => Ok(()),
            Err(TransportError::Protocol(ProtocolError::DeviceRejected {
                cmd: CMD_SET_ANC_MODE,
                code: Some(0x05),
            })) if payload.len() > 2 => {
                // Some firmware revisions (e.g. MOMENTUM 5 FW 6.21.5) return the full
                // pair table from 0x1A01 but reject multi-pair writes on 0x1A00 with 0x05;
                // retry with just the updated (mode_id, value) pair.
                self.send(CMD_SET_ANC_MODE, &[mode_id, value])?;
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    pub fn set_noise_mode(
        &mut self,
        mode: NoiseMode,
        current_table: &AncModeTable,
    ) -> Result<(), TransportError> {
        match mode {
            NoiseMode::AdaptiveAnc => {
                let _ = self.send(CMD_SET_TRANSPARENCY_STATUS, &[0]);
                self.send(CMD_SET_ANC_ENABLED, &[1])?;
                self.set_anc_mode_value(ANC_MODE_ID_ADAPTIVE, 1, current_table)?;
            }
            NoiseMode::CustomAnc => {
                let _ = self.send(CMD_SET_TRANSPARENCY_STATUS, &[0]);
                self.send(CMD_SET_ANC_ENABLED, &[1])?;
                self.set_anc_mode_value(ANC_MODE_ID_ADAPTIVE, 0, current_table)?;
            }
            NoiseMode::Transparency => {
                self.send(CMD_SET_ANC_ENABLED, &[1])?;
                self.send(CMD_SET_TRANSPARENCY_STATUS, &[1])?;
            }
            NoiseMode::Off => {
                let _ = self.send(CMD_SET_TRANSPARENCY_STATUS, &[0]);
                self.send(CMD_SET_ANC_ENABLED, &[0])?;
            }
        }
        Ok(())
    }

    pub fn set_anc_level(&mut self, level: u8) -> Result<(), TransportError> {
        self.send(CMD_SET_ANC_LEVEL, &[level.min(100)])?;
        Ok(())
    }

    pub fn set_transparency_level(&mut self, level: u8) -> Result<(), TransportError> {
        self.send(CMD_SET_TRANSPARENCY_LEVEL, &[level.min(100)])?;
        Ok(())
    }

    pub fn set_anti_wind(
        &mut self,
        mode: AntiWindMode,
        current_table: &AncModeTable,
    ) -> Result<(), TransportError> {
        self.set_anc_mode_value(ANC_MODE_ID_ANTI_WIND, mode as u8, current_table)
    }

    pub fn set_transparency_pause(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_TRANSPARENCY_PAUSE, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_eq_band(&mut self, band: usize, gain_db: f32) -> Result<(), TransportError> {
        let payload = encode_eq_band_gain(band, gain_db);
        self.send(CMD_SET_EQ_BAND, &payload)?;
        Ok(())
    }

    pub fn apply_eq_curve(&mut self, gains: &[f32]) -> Result<(), TransportError> {
        for (band, &gain) in gains.iter().enumerate() {
            self.set_eq_band(band, gain)?;
        }
        Ok(())
    }

    pub fn set_bass_boost(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_BASS_BOOST, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_sound_mode(&mut self, mode: SoundMode) -> Result<(), TransportError> {
        self.send(CMD_SET_SOUND_MODE, &[0x00, mode as u8])?;
        Ok(())
    }

    pub fn set_immersive_audio(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_IMMERSIVE_AUDIO, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_head_tracking(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_HEAD_TRACKING, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_battery_protection(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_BATTERY_PROTECTION, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError> {
        self.send(CMD_SET_SIDETONE, &[level.min(3)])?;
        Ok(())
    }

    pub fn set_on_head_detection(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_ON_HEAD_DETECTION, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_smart_pause(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_SMART_PAUSE, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_auto_answer(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_AUTO_ANSWER, &[u8::from(enabled)])?;
        Ok(())
    }

    pub fn set_comfort_call(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_COMFORT_CALL, &[u8::from(enabled)])?;
        Ok(())
    }

    /// Touch controls are inverted on wire: `0` = enabled, `1` = locked/disabled.
    pub fn set_touch_controls(&mut self, enabled: bool) -> Result<(), TransportError> {
        self.send(CMD_SET_TOUCH_LOCK, &[u8::from(!enabled)])?;
        Ok(())
    }

    pub fn set_auto_power_off(&mut self, seconds: u16) -> Result<(), TransportError> {
        let payload = encode_auto_power_off(seconds);
        self.send(CMD_SET_AUTO_POWER_OFF, &payload)?;
        Ok(())
    }

    pub fn set_audio_prompt_mode(&mut self, mode: AudioPromptMode) -> Result<(), TransportError> {
        self.send(CMD_SET_AUDIO_PROMPT_MODE, &[mode as u8])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::simulator::SimulatedTransport;

    #[test]
    fn simulator_roundtrip_momentum5_and_mtw5() {
        for model in [
            DeviceModel::Momentum5,
            DeviceModel::MomentumTrueWireless5,
            DeviceModel::Momentum4,
        ] {
            let mut client = HeadsetClient::new(Box::new(SimulatedTransport::for_model(model)));
            let state = client.read_full_state().unwrap();
            assert_eq!(state.model, model);
            assert!(state.connected);
            assert_eq!(state.eq_gains.len(), 5);

            client.apply_eq_curve(&[1.0, -1.5, 0.5, 2.0, 3.0]).unwrap();
            client.set_touch_controls(false).unwrap();
            let updated = client.read_full_state().unwrap();
            assert_eq!(updated.eq_gains, vec![1.0, -1.5, 0.5, 2.0, 3.0]);
            assert!(!updated.touch_controls_enabled);
        }
    }

    #[test]
    fn battery_protection_is_hard_blocked_on_momentum4() {
        let mut client =
            HeadsetClient::new(Box::new(SimulatedTransport::for_model(DeviceModel::Momentum4)));
        let state = client.read_full_state().unwrap();
        assert_eq!(state.model, DeviceModel::Momentum4);
        assert!(matches!(
            client.set_battery_protection(true),
            Err(TransportError::Protocol(
                crate::protocol::gaia::ProtocolError::BlockedCommand(_, CMD_SET_BATTERY_PROTECTION)
            ))
        ));
    }

    struct FailingTransport;

    impl GaiaTransport for FailingTransport {
        fn exchange(
            &mut self,
            _vendor: u16,
            command: u16,
            _payload: &[u8],
        ) -> Result<crate::protocol::gaia::GaiaFrame, TransportError> {
            Err(TransportError::Timeout(command))
        }

        fn description(&self) -> String {
            "Failing test transport".into()
        }

        fn is_simulated(&self) -> bool {
            true
        }
    }

    #[test]
    fn transport_timeout_propagates_from_commands() {
        let mut client = HeadsetClient::new(Box::new(FailingTransport));
        assert!(matches!(
            client.set_bass_boost(true),
            Err(TransportError::Timeout(_))
        ));
    }

    struct SinglePairAncTransport {
        sent: Vec<(u16, Vec<u8>)>,
    }

    impl GaiaTransport for SinglePairAncTransport {
        fn exchange(
            &mut self,
            vendor: u16,
            command: u16,
            payload: &[u8],
        ) -> Result<crate::protocol::gaia::GaiaFrame, TransportError> {
            self.sent.push((command, payload.to_vec()));
            if command == CMD_SET_ANC_MODE && payload.len() > 2 {
                return Err(TransportError::Protocol(ProtocolError::DeviceRejected {
                    cmd: command,
                    code: Some(0x05),
                }));
            }
            Ok(crate::protocol::gaia::GaiaFrame {
                vendor,
                command: command | 0x0100,
                payload: vec![],
            })
        }

        fn description(&self) -> String {
            "Single-pair ANC test transport".into()
        }

        fn is_simulated(&self) -> bool {
            true
        }
    }

    #[test]
    fn anc_mode_falls_back_to_single_pair_on_error_5() {
        let mut client = HeadsetClient::new(Box::new(SinglePairAncTransport { sent: Vec::new() }));
        let table = AncModeTable::decode(&[0x01, 0x01, 0x03, 0x01, 0x02, 0x00]).unwrap();
        client.set_noise_mode(NoiseMode::CustomAnc, &table).unwrap();
    }
}
