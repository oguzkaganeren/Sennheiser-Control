use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

const MAX_PACKETS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug)]
pub struct PacketLog {
    entries: VecDeque<PacketEntry>,
    max_entries: usize,
}

impl PacketLog {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(max_entries),
            max_entries,
        }
    }

    pub fn record(
        &mut self,
        direction: PacketDirection,
        vendor: u16,
        command: u16,
        payload: &[u8],
        note: Option<String>,
    ) {
        if self.entries.len() >= self.max_entries {
            self.entries.pop_front();
        }
        self.entries.push_back(PacketEntry {
            direction,
            vendor,
            command,
            payload_hex: format_hex(payload),
            note,
        });
    }

    pub fn recent(&self, limit: usize, filter: Option<PacketDirection>) -> Vec<PacketEntry> {
        self.recent_matching(limit, filter, "")
    }

    pub fn recent_matching(
        &self,
        limit: usize,
        filter: Option<PacketDirection>,
        query: &str,
    ) -> Vec<PacketEntry> {
        let needle = query
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches("0X")
            .to_ascii_lowercase();
        self.entries
            .iter()
            .rev()
            .filter(|e| filter.is_none_or(|dir| e.direction == dir))
            .filter(|e| {
                if needle.is_empty() {
                    return true;
                }
                let cmd_hex = format!("{:04x}", e.command);
                cmd_hex.contains(&needle)
                    || e.payload_hex.to_ascii_lowercase().contains(&needle)
                    || e.note
                        .as_deref()
                        .is_some_and(|n| n.to_ascii_lowercase().contains(&needle))
            })
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn export_json(&self) -> Result<String, serde_json::Error> {
        let items: Vec<&PacketEntry> = self.entries.iter().collect();
        serde_json::to_string_pretty(&items)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn log_store() -> &'static Mutex<PacketLog> {
    static STORE: OnceLock<Mutex<PacketLog>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(PacketLog::new(MAX_PACKETS)))
}

pub fn record(
    direction: PacketDirection,
    vendor: u16,
    command: u16,
    payload: &[u8],
    note: Option<String>,
) {
    if let Ok(mut guard) = log_store().lock() {
        guard.record(direction, vendor, command, payload, note);
    }
}

pub fn recent_packets_filtered(limit: usize, filter: Option<PacketDirection>) -> Vec<PacketEntry> {
    let Ok(guard) = log_store().lock() else {
        return Vec::new();
    };
    guard.recent(limit, filter)
}

pub fn clear_packets() {
    if let Ok(mut guard) = log_store().lock() {
        guard.clear();
    }
}

pub fn export_packets_json() -> Result<std::path::PathBuf, String> {
    let json = {
        let guard = log_store().lock().map_err(|e| e.to_string())?;
        guard.export_json().map_err(|e| e.to_string())?
    };
    let dir = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("sennheiser-control");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("gaia-packets.json");
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_hex_and_tracks_recent_packets() {
        let mut log = PacketLog::new(10);
        log.record(PacketDirection::Tx, 0x0495, 0x1206, &[0x01, 0x0A, 0xFF], None);
        log.record(
            PacketDirection::Rx,
            0x0495,
            0x1206,
            b"M5",
            Some("Model ID".into()),
        );
        log.record(
            PacketDirection::Blocked,
            0x0495,
            0x0040,
            &[],
            Some("Factory reset blocked".into()),
        );

        let items = log.recent(10, None);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].direction, PacketDirection::Blocked);
        assert_eq!(items[0].payload_hex, "—");
        assert_eq!(items[1].direction, PacketDirection::Rx);
        assert_eq!(items[1].payload_hex, "4D 35");
        assert_eq!(items[2].direction, PacketDirection::Tx);
        assert_eq!(items[2].payload_hex, "01 0A FF");

        let only_rx = log.recent(10, Some(PacketDirection::Rx));
        assert_eq!(only_rx.len(), 1);
        assert_eq!(only_rx[0].command, 0x1206);

        let only_blk = log.recent(10, Some(PacketDirection::Blocked));
        assert_eq!(only_blk.len(), 1);
        assert_eq!(only_blk[0].command, 0x0040);

        let by_cmd = log.recent_matching(10, None, "0x1206");
        assert_eq!(by_cmd.len(), 2);

        let by_note = log.recent_matching(10, None, "factory reset");
        assert_eq!(by_note.len(), 1);
        assert_eq!(by_note[0].command, 0x0040);

        let json = log.export_json().unwrap();
        assert!(json.contains("\"BLOCKED\""));
        assert!(json.contains("Factory reset blocked"));
    }
}
