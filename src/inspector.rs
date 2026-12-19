use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

const MAX_PACKETS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketDirection {
    Tx,
    Rx,
    Blocked,
}

impl PacketDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::Blocked => "BLK",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacketEntry {
    pub direction: PacketDirection,
    pub vendor: u16,
    pub command: u16,
    pub payload_hex: String,
    pub note: Option<String>,
}

fn format_hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "—".into();
    }
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02X}");
    }
    out
}

fn log_store() -> &'static Mutex<VecDeque<PacketEntry>> {
    static STORE: OnceLock<Mutex<VecDeque<PacketEntry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_PACKETS)))
}

pub fn record(
    direction: PacketDirection,
    vendor: u16,
    command: u16,
    payload: &[u8],
    note: Option<String>,
) {
    if let Ok(mut guard) = log_store().lock() {
        if guard.len() >= MAX_PACKETS {
            guard.pop_front();
        }
        guard.push_back(PacketEntry {
            direction,
            vendor,
            command,
            payload_hex: format_hex(payload),
            note,
        });
    }
}

pub fn recent_packets(limit: usize) -> Vec<PacketEntry> {
    let Ok(guard) = log_store().lock() else {
        return Vec::new();
    };
    guard.iter().rev().take(limit).cloned().collect()
}

pub fn clear_packets() {
    if let Ok(mut guard) = log_store().lock() {
        guard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_hex_and_tracks_recent_packets() {
        clear_packets();
        record(PacketDirection::Tx, 0x0495, 0x1206, &[0x01, 0x0A, 0xFF], None);
        record(
            PacketDirection::Rx,
            0x0495,
            0x1206,
            b"M5",
            Some("Model ID".into()),
        );
        let items = recent_packets(10);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].direction, PacketDirection::Rx);
        assert_eq!(items[0].payload_hex, "4D 35");
        assert_eq!(items[1].direction, PacketDirection::Tx);
        assert_eq!(items[1].payload_hex, "01 0A FF");
    }
}
