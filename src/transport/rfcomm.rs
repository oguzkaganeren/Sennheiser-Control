use std::io::{self, Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::protocol::commands::{CMD_GET_ANC_ENABLED, CMD_GET_MODEL_ID};
use crate::protocol::gaia::{
    GaiaFrame, ProtocolError, VENDOR_SENNHEISER, encode_frame, parse_frames,
};

use super::{DiscoveredDevice, GaiaTransport, TransportError};

/// RFCOMM channels commonly used by Sennheiser MOMENTUM / MTW / ACCENTUM headsets.
const COMMON_RFCOMM_CHANNELS: &[u8] = &[2, 1, 15, 14, 12, 3, 4, 5, 6, 7, 8, 9, 10, 11];

#[cfg(target_os = "linux")]
const AF_BLUETOOTH: libc::c_int = 31;
#[cfg(target_os = "linux")]
const BTPROTO_RFCOMM: libc::c_int = 3;

#[cfg(target_os = "linux")]
#[repr(C)]
struct SockAddrRc {
    rc_family: libc::sa_family_t,
    rc_bdaddr: [u8; 6],
    rc_channel: u8,
}

/// Parses a `AA:BB:CC:DD:EE:FF` MAC string into little-endian `bdaddr_t` bytes.
pub fn parse_mac_le(mac: &str) -> Result<[u8; 6], TransportError> {
    let parts: Vec<&str> = mac.trim().split(':').collect();
    if parts.len() != 6 {
        return Err(TransportError::InvalidMac(mac.to_string()));
    }
    let mut out = [0u8; 6];
    for (i, part) in parts.iter().enumerate() {
        let byte = u8::from_str_radix(part, 16)
            .map_err(|_| TransportError::InvalidMac(mac.to_string()))?;
        // Linux BlueZ bdaddr_t stores bytes in reverse (little-endian) order.
        out[5 - i] = byte;
    }
    Ok(out)
}

/// Discovers Bluetooth devices known to BlueZ via `bluetoothctl`.
pub fn discover_bluetooth_devices() -> Vec<DiscoveredDevice> {
    let connected_macs = query_bluetoothctl_devices(&["devices", "Connected"]);
    let paired = query_bluetoothctl_devices(&["devices", "Paired"]);

    let mut devices: Vec<DiscoveredDevice> = Vec::new();

    for (mac, name) in &connected_macs {
        devices.push(DiscoveredDevice {
            mac: mac.clone(),
            name: name.clone(),
            connected: true,
            is_likely_sennheiser: is_sennheiser_name(name),
        });
    }

    for (mac, name) in paired {
        if !devices.iter().any(|d| d.mac.eq_ignore_ascii_case(&mac)) {
            devices.push(DiscoveredDevice {
                mac,
                name: name.clone(),
                connected: false,
                is_likely_sennheiser: is_sennheiser_name(&name),
            });
        }
    }

    // Sort: connected Sennheiser first, then connected other, then paired Sennheiser.
    devices.sort_by_key(|d| (!d.connected, !d.is_likely_sennheiser, d.name.clone()));
    devices
}

fn is_sennheiser_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("MOMENTUM")
        || upper.contains("SENNHEISER")
        || upper.contains("ACCENTUM")
        || upper.contains("MTW")
        || upper.contains("M4AEBT")
        || upper.contains("M5AEBT")
        || upper.contains("HDB 630")
}

fn query_bluetoothctl_devices(args: &[&str]) -> Vec<(String, String)> {
    let Ok(output) = Command::new("bluetoothctl").args(args).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ')?;
            Some((mac.trim().to_string(), name.trim().to_string()))
        })
        .collect()
}

/// Native Linux Bluetooth RFCOMM GAIA v3 transport.
pub struct RfcommTransport {
    mac: String,
    channel: u8,
    file: std::fs::File,
    rx_buf: Vec<u8>,
}

impl RfcommTransport {
    /// Connects to `mac` by probing common GAIA RFCOMM channels and verifying with a safe read.
    #[cfg(target_os = "linux")]
    pub fn connect(mac: &str) -> Result<Self, TransportError> {
        let bdaddr = parse_mac_le(mac)?;

        for &channel in COMMON_RFCOMM_CHANNELS {
            match Self::try_channel(mac, bdaddr, channel) {
                Ok(mut transport) => {
                    // Verify GAIA responsiveness using Model ID or ANC status.
                    if transport
                        .exchange(VENDOR_SENNHEISER, CMD_GET_MODEL_ID, &[])
                        .is_ok()
                        || transport
                            .exchange(VENDOR_SENNHEISER, CMD_GET_ANC_ENABLED, &[])
                            .is_ok()
                    {
                        return Ok(transport);
                    }
                }
                Err(_) => continue,
            }
        }

        Err(TransportError::NoGaiaChannel {
            mac: mac.to_string(),
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub fn connect(mac: &str) -> Result<Self, TransportError> {
        Err(TransportError::NoGaiaChannel {
            mac: mac.to_string(),
        })
    }

    #[cfg(target_os = "linux")]
    fn try_channel(mac: &str, bdaddr: [u8; 6], channel: u8) -> Result<Self, TransportError> {
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, BTPROTO_RFCOMM) };
        if fd < 0 {
            return Err(TransportError::Io(io::Error::last_os_error()));
        }

        // Wrap immediately so any early return closes the socket.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };

        let tv = libc::timeval {
            tv_sec: 3,
            tv_usec: 0,
        };
        unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&raw const tv).cast(),
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            );
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_SNDTIMEO,
                (&raw const tv).cast(),
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            );
        }

        let addr = SockAddrRc {
            rc_family: AF_BLUETOOTH as libc::sa_family_t,
            rc_bdaddr: bdaddr,
            rc_channel: channel,
        };

        let rc = unsafe {
            libc::connect(
                fd,
                (&raw const addr).cast(),
                std::mem::size_of::<SockAddrRc>() as libc::socklen_t,
            )
        };
        if rc < 0 {
            return Err(TransportError::Io(io::Error::last_os_error()));
        }

        let file = std::fs::File::from(owned);
        Ok(Self {
            mac: mac.to_string(),
            channel,
            file,
            rx_buf: Vec::new(),
        })
    }
}

impl GaiaTransport for RfcommTransport {
    fn exchange(
        &mut self,
        vendor: u16,
        command: u16,
        payload: &[u8],
    ) -> Result<GaiaFrame, TransportError> {
        let frame = encode_frame(vendor, command, payload)?;
        self.file.write_all(&frame)?;
        self.file.flush()?;

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut chunk = [0u8; 512];

        loop {
            let (frames, leftover) = parse_frames(&self.rx_buf);
            self.rx_buf = leftover;

            for pkt in frames {
                if pkt.vendor != vendor {
                    continue;
                }
                if pkt.is_ok_for(command) {
                    return Ok(pkt);
                }
                if pkt.is_err_for(command) {
                    return Err(TransportError::Protocol(ProtocolError::DeviceRejected {
                        cmd: command,
                        code: pkt.payload.first().copied(),
                    }));
                }
            }

            if Instant::now() >= deadline {
                return Err(TransportError::Timeout(command));
            }

            match self.file.read(&mut chunk) {
                Ok(0) => return Err(TransportError::Disconnected),
                Ok(n) => self.rx_buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut => {
                    return Err(TransportError::Timeout(command));
                }
                Err(e) => return Err(TransportError::Io(e)),
            }
        }
    }

    fn description(&self) -> String {
        format!("Bluetooth RFCOMM {} (ch {})", self.mac, self.channel)
    }

    fn is_simulated(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mac_in_bluez_little_endian_order() {
        let bytes = parse_mac_le("80:C3:BA:12:34:56").unwrap();
        assert_eq!(bytes, [0x56, 0x34, 0x12, 0xBA, 0xC3, 0x80]);
    }
}
