use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::protocol::commands::{CMD_GET_ANC_ENABLED, CMD_GET_MODEL_ID};
use crate::protocol::gaia::{
    GaiaFrame, ProtocolError, VENDOR_SENNHEISER, encode_frame, parse_frames,
};

use super::{DiscoveredDevice, GaiaTransport, TransportError};

/// RFCOMM channels commonly used by Sennheiser MOMENTUM / MTW / ACCENTUM headsets.
const COMMON_RFCOMM_CHANNELS: &[u8] = &[2, 1, 15, 14, 12, 3, 4, 5, 6, 7, 8, 9, 10, 11];

fn channel_cache_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("sennheiser-control").join("channels.json"))
}

fn load_cached_channel(mac: &str) -> Option<u8> {
    let path = channel_cache_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    let map: HashMap<String, u8> = serde_json::from_str(&text).ok()?;
    map.get(&mac.to_ascii_uppercase()).copied()
}

fn save_cached_channel(mac: &str, channel: u8) {
    let Some(path) = channel_cache_path() else {
        return;
    };
    let mut map: HashMap<String, u8> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    map.insert(mac.to_ascii_uppercase(), channel);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&map) {
        let _ = std::fs::write(path, json);
    }
}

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

/// Discovers Bluetooth devices known to BlueZ via D-Bus (`org.bluez.ObjectManager`),
/// falling back to `bluetoothctl` if the system bus is unavailable.
pub fn discover_bluetooth_devices() -> Vec<DiscoveredDevice> {
    let mut devices = discover_bluez_dbus().unwrap_or_else(discover_via_bluetoothctl);

    // Sort: connected Sennheiser first, then connected other, then paired Sennheiser.
    devices.sort_by_key(|d| (!d.connected, !d.is_likely_sennheiser, d.name.clone()));
    devices
}

fn discover_bluez_dbus() -> Option<Vec<DiscoveredDevice>> {
    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    type InterfaceMap = HashMap<String, HashMap<String, OwnedValue>>;
    type ManagedObjects = HashMap<OwnedObjectPath, InterfaceMap>;

    let conn = Connection::system().ok()?;
    let reply = conn
        .call_method(
            Some("org.bluez"),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .ok()?;
    let objects: ManagedObjects = reply.body().deserialize().ok()?;

    let mut devices = Vec::new();
    for ifaces in objects.into_values() {
        let Some(props) = ifaces.get("org.bluez.Device1") else {
            continue;
        };
        let connected = props
            .get("Connected")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false);
        let paired = props
            .get("Paired")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false);
        if !connected && !paired {
            continue;
        }
        let Some(mac) = props
            .get("Address")
            .and_then(|v| String::try_from(v.clone()).ok())
        else {
            continue;
        };
        let name = props
            .get("Alias")
            .or_else(|| props.get("Name"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| mac.clone());
        if !devices
            .iter()
            .any(|d: &DiscoveredDevice| d.mac.eq_ignore_ascii_case(&mac))
        {
            devices.push(DiscoveredDevice {
                is_likely_sennheiser: is_sennheiser_name(&name),
                mac,
                name,
                connected,
            });
        }
    }
    Some(devices)
}

fn discover_via_bluetoothctl() -> Vec<DiscoveredDevice> {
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
    /// Connects to `mac` by trying the cached RFCOMM channel first, then probing common channels.
    #[cfg(target_os = "linux")]
    pub fn connect(mac: &str) -> Result<Self, TransportError> {
        let bdaddr = parse_mac_le(mac)?;

        let mut candidates = Vec::with_capacity(COMMON_RFCOMM_CHANNELS.len() + 1);
        if let Some(cached) = load_cached_channel(mac) {
            candidates.push(cached);
        }
        for &ch in COMMON_RFCOMM_CHANNELS {
            if !candidates.contains(&ch) {
                candidates.push(ch);
            }
        }

        for channel in candidates {
            match Self::try_channel(mac, bdaddr, channel, Duration::from_millis(800)) {
                Ok(mut transport) => {
                    // Verify GAIA responsiveness using Model ID or ANC status.
                    if transport
                        .exchange_with_timeout(
                            VENDOR_SENNHEISER,
                            CMD_GET_MODEL_ID,
                            &[],
                            Duration::from_millis(900),
                        )
                        .is_ok()
                        || transport
                            .exchange_with_timeout(
                                VENDOR_SENNHEISER,
                                CMD_GET_ANC_ENABLED,
                                &[],
                                Duration::from_millis(900),
                            )
                            .is_ok()
                    {
                        transport.set_socket_timeout(Duration::from_secs(2));
                        save_cached_channel(mac, channel);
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
    fn set_socket_timeout(&self, timeout: Duration) {
        let tv = libc::timeval {
            tv_sec: timeout.as_secs() as libc::time_t,
            tv_usec: timeout.subsec_micros() as libc::suseconds_t,
        };
        let fd = self.file.as_raw_fd();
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
    }

    #[cfg(target_os = "linux")]
    fn try_channel(
        mac: &str,
        bdaddr: [u8; 6],
        channel: u8,
        timeout: Duration,
    ) -> Result<Self, TransportError> {
        let fd = unsafe {
            libc::socket(
                AF_BLUETOOTH,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
                BTPROTO_RFCOMM,
            )
        };
        if fd < 0 {
            return Err(TransportError::Io(io::Error::last_os_error()));
        }

        // Wrap immediately so any early return closes the socket.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };

        let tv = libc::timeval {
            tv_sec: timeout.as_secs() as libc::time_t,
            tv_usec: timeout.subsec_micros() as libc::suseconds_t,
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

    fn exchange_with_timeout(
        &mut self,
        vendor: u16,
        command: u16,
        payload: &[u8],
        timeout: Duration,
    ) -> Result<GaiaFrame, TransportError> {
        let frame = encode_frame(vendor, command, payload)?;
        self.file.write_all(&frame)?;
        self.file.flush()?;

        let deadline = Instant::now() + timeout;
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
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::TimedOut =>
                {
                    return Err(TransportError::Timeout(command));
                }
                Err(e) => return Err(TransportError::Io(e)),
            }
        }
    }
}

impl GaiaTransport for RfcommTransport {
    fn exchange(
        &mut self,
        vendor: u16,
        command: u16,
        payload: &[u8],
    ) -> Result<GaiaFrame, TransportError> {
        self.exchange_with_timeout(vendor, command, payload, Duration::from_secs(2))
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
