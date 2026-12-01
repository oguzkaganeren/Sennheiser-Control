use thiserror::Error;

/// GAIA v3 start-of-frame marker.
pub const MAGIC: [u8; 2] = [0xFF, 0x03];

/// Sennheiser Electronic GmbH & Co. KG Bluetooth SIG / GAIA vendor ID.
pub const VENDOR_SENNHEISER: u16 = 0x0495;

/// Qualcomm GAIA Core vendor ID.
pub const VENDOR_QUALCOMM: u16 = 0x001D;

/// SDP UUID for the Sennheiser GAIA RFCOMM control channel.
pub const GAIA_SERVICE_UUID: &str = "A2129FF3-081B-4C45-8AFE-469D9C4842EC";

/// Maximum payload bytes in a single unextended GAIA v3 TX frame.
pub const MAX_TX_PAYLOAD: usize = 255;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("payload length {0} exceeds GAIA maximum ({MAX_TX_PAYLOAD})")]
    PayloadTooLarge(usize),

    #[error("command 0x{1:04X} (vendor 0x{0:04X}) is blocked for hardware safety")]
    BlockedCommand(u16, u16),

    #[error("headset rejected command 0x{cmd:04X} with error code {code:?}")]
    DeviceRejected { cmd: u16, code: Option<u8> },

    #[error("malformed payload for {context}: {detail}")]
    InvalidPayload {
        context: &'static str,
        detail: String,
    },

    #[error("feature not supported on {model}: {feature}")]
    UnsupportedFeature { model: String, feature: &'static str },
}

/// Classification of a GAIA v3 command word's response/packet type bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    Command,
    Notification,
    Response,
    Error,
}

impl PacketKind {
    pub fn from_command_word(word: u16) -> Self {
        match word & 0x0180 {
            0x0000 => Self::Command,
            0x0080 => Self::Notification,
            0x0100 => Self::Response,
            0x0180 => Self::Error,
            _ => unreachable!(),
        }
    }
}

/// Decoded GAIA v3 frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GaiaFrame {
    pub vendor: u16,
    pub command: u16,
    pub payload: Vec<u8>,
}

impl GaiaFrame {
    pub fn kind(&self) -> PacketKind {
        PacketKind::from_command_word(self.command)
    }

    /// Base command ID with response/error/notification type bits stripped.
    pub fn base_command(&self) -> u16 {
        self.command & !0x0180
    }

    pub fn is_ok_for(&self, cmd: u16) -> bool {
        self.command == (cmd | 0x0100)
    }

    pub fn is_err_for(&self, cmd: u16) -> bool {
        self.command == (cmd | 0x0180)
    }
}

/// Returns `true` if a command is known to be hazardous or destructive
/// (factory reset, firmware upgrade, unpairing, link/power-off hazards).
pub fn is_blocked_command(vendor: u16, command: u16) -> bool {
    let base = command & !0x0180;
    match vendor {
        VENDOR_SENNHEISER => matches!(
            base,
            0x0040          // Factory reset
            | 0x0200..=0x02FF // Firmware upgrade
            | 0x0605        // Power/link hazard
            | 0x0607        // Known to take M4 offline (requires power cycle)
            | 0x0613        // Link reset hazard
            | 0x0685        // Link reset hazard
            | 0x0817        // Unverified action on device index
            | 0x1403        // Forgets / disconnects paired device
            | 0x1405        // Delete paired device
            | 0x1406        // Delete entire paired device list
            | 0x1604        // Reset MMI config
        ),
        VENDOR_QUALCOMM => matches!(
            base,
            0x0009 | 0x000A | 0x000D | 0x0601 | 0x0803 | 0x0804 | 0x0C00..=0x0CFF
        ),
        _ => true,
    }
}

/// Encodes a GAIA v3 frame: `FF 03 00 LL <vendor:u16 BE> <command:u16 BE> <payload>`.
pub fn encode_frame(
    vendor: u16,
    command: u16,
    payload: &[u8],
) -> Result<Vec<u8>, ProtocolError> {
    if is_blocked_command(vendor, command) {
        return Err(ProtocolError::BlockedCommand(vendor, command));
    }
    if payload.len() > MAX_TX_PAYLOAD {
        return Err(ProtocolError::PayloadTooLarge(payload.len()));
    }

    let mut frame = Vec::with_capacity(8 + payload.len());
    frame.extend_from_slice(&MAGIC);
    frame.push(0x00); // flags: no checksum, 8-bit length
    frame.push(payload.len() as u8);
    frame.extend_from_slice(&vendor.to_be_bytes());
    frame.extend_from_slice(&command.to_be_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Parses all complete GAIA v3 frames from `buffer`, returning `(frames, leftover_bytes)`.
pub fn parse_frames(buffer: &[u8]) -> (Vec<GaiaFrame>, Vec<u8>) {
    let mut frames = Vec::new();
    let mut offset = 0;

    while buffer.len().saturating_sub(offset) >= 8 {
        if buffer[offset] != MAGIC[0] || buffer[offset + 1] != MAGIC[1] {
            if let Some(rel) = buffer[offset + 1..]
                .windows(2)
                .position(|w| w == MAGIC)
            {
                offset += 1 + rel;
                continue;
            } else {
                // Keep trailing 0xFF in case next read starts with 0x03.
                if buffer.last() == Some(&MAGIC[0]) {
                    return (frames, vec![MAGIC[0]]);
                }
                return (frames, Vec::new());
            }
        }

        let flags = buffer[offset + 2];
        let has_checksum = (flags & 0x01) != 0;
        let payload_len = if (flags & 0x02) != 0 {
            // 16-bit length (rare)
            u16::from_be_bytes([buffer[offset + 2] & !0x03, buffer[offset + 3]]) as usize
        } else {
            buffer[offset + 3] as usize
        };

        let total = 8 + payload_len + usize::from(has_checksum);
        if buffer.len() - offset < total {
            break;
        }

        let vendor = u16::from_be_bytes([buffer[offset + 4], buffer[offset + 5]]);
        let command = u16::from_be_bytes([buffer[offset + 6], buffer[offset + 7]]);
        let payload = buffer[offset + 8..offset + 8 + payload_len].to_vec();

        frames.push(GaiaFrame {
            vendor,
            command,
            payload,
        });
        offset += total;
    }

    (frames, buffer[offset..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_and_parse_roundtrip() {
        let bytes = encode_frame(VENDOR_SENNHEISER, 0x1A02, &[75]).unwrap();
        assert_eq!(bytes, vec![0xFF, 0x03, 0x00, 0x01, 0x04, 0x95, 0x1A, 0x02, 75]);

        let (frames, leftover) = parse_frames(&bytes);
        assert!(leftover.is_empty());
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].vendor, VENDOR_SENNHEISER);
        assert_eq!(frames[0].command, 0x1A02);
        assert_eq!(frames[0].payload, vec![75]);
    }

    #[test]
    fn blocked_commands_are_rejected() {
        assert!(matches!(
            encode_frame(VENDOR_SENNHEISER, 0x0607, &[]),
            Err(ProtocolError::BlockedCommand(0x0495, 0x0607))
        ));
        assert!(matches!(
            encode_frame(VENDOR_SENNHEISER, 0x1403, &[0]),
            Err(ProtocolError::BlockedCommand(0x0495, 0x1403))
        ));
        assert!(matches!(
            encode_frame(VENDOR_SENNHEISER, 0x0040, &[]),
            Err(ProtocolError::BlockedCommand(0x0495, 0x0040))
        ));
    }

    #[test]
    fn parse_handles_garbage_and_partial_frames() {
        let mut stream = vec![0x11, 0x22, 0xFF];
        stream.extend(encode_frame(VENDOR_SENNHEISER, 0x1B05, &[1]).unwrap());
        stream.extend([0xFF, 0x03, 0x00, 0x02, 0x04]); // partial second frame

        let (frames, leftover) = parse_frames(&stream);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].command, 0x1B05);
        assert_eq!(frames[0].payload, vec![1]);
        assert_eq!(leftover, vec![0xFF, 0x03, 0x00, 0x02, 0x04]);
    }
}
