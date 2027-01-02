use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use zbus::blocking::{Connection, connection::Builder};
use zbus::interface;

use crate::cli::StatusOutput;
use crate::device::{HeadsetState, NoiseMode};
use crate::protocol::presets::load_all_presets;

pub const DBUS_BUS_NAME: &str = "org.sennheiser.Control";
pub const DBUS_OBJECT_PATH: &str = "/org/sennheiser/Control";
pub const DBUS_INTERFACE: &str = "org.sennheiser.Control";

/// Commands sent from external surfaces (system tray or D-Bus clients) into the GUI event loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalCommand {
    SetNoiseMode(NoiseMode),
    CycleNoiseMode,
    SetEqPreset(String),
    SetBassBoost(bool),
    SetSpatialAudio(bool),
    SetDefaultOutput { sink_id: u32, sink_name: String },
    ShowWindow,
    Refresh,
    Quit,
}

/// Thread-safe snapshot exposed over D-Bus.
#[derive(Debug, Clone, Default)]
pub struct SharedSnapshot {
    pub status_json: String,
    pub presets: Vec<String>,
}

impl SharedSnapshot {
    pub fn from_state(state: &HeadsetState, matched_preset: Option<&str>, presets: Vec<String>) -> Self {
        let out = StatusOutput::from((state, matched_preset));
        let status_json = serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into());
        Self {
            status_json,
            presets,
        }
    }
}

pub fn parse_noise_mode_str(raw: &str) -> Option<NoiseMode> {
    match raw.to_ascii_lowercase().as_str() {
        "adaptive" | "adaptive-anc" => Some(NoiseMode::AdaptiveAnc),
        "custom" | "custom-anc" | "anc" => Some(NoiseMode::CustomAnc),
        "transparency" | "transparent" | "ambient" => Some(NoiseMode::Transparency),
        "off" | "none" => Some(NoiseMode::Off),
        _ => None,
    }
}

fn resolve_preset_name<'a>(known: &'a [String], query: &str) -> Option<&'a str> {
    let needle = query.trim();
    if needle.is_empty() {
        return None;
    }
    known
        .iter()
        .find(|p| p.eq_ignore_ascii_case(needle))
        .map(String::as_str)
}

struct ControlService {
    snapshot: Arc<Mutex<SharedSnapshot>>,
    tx: mpsc::Sender<ExternalCommand>,
}

#[interface(name = "org.sennheiser.Control")]
impl ControlService {
    fn get_status(&self) -> String {
        self.snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status_json
            .clone()
    }

    fn list_presets(&self) -> Vec<String> {
        let stored = self
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .presets
            .clone();
        if stored.is_empty() {
            load_all_presets().into_iter().map(|p| p.name).collect()
        } else {
            stored
        }
    }

    #[zbus(signal)]
    async fn status_changed(
        signal_emitter: &zbus::object_server::SignalEmitter<'_>,
        status_json: &str,
    ) -> zbus::Result<()>;

    fn set_noise_mode(&self, mode: &str) -> bool {
        let Some(parsed) = parse_noise_mode_str(mode) else {
            return false;
        };
        self.tx.send(ExternalCommand::SetNoiseMode(parsed)).is_ok()
    }

    fn cycle_noise_mode(&self) -> bool {
        self.tx.send(ExternalCommand::CycleNoiseMode).is_ok()
    }

    fn set_eq_preset(&self, name: &str) -> bool {
        let known = self.list_presets();
        let Some(canonical) = resolve_preset_name(&known, name) else {
            return false;
        };
        self.tx
            .send(ExternalCommand::SetEqPreset(canonical.to_string()))
            .is_ok()
    }

    fn set_bass_boost(&self, enabled: bool) -> bool {
        self.tx.send(ExternalCommand::SetBassBoost(enabled)).is_ok()
    }

    fn set_spatial_audio(&self, enabled: bool) -> bool {
        self.tx
            .send(ExternalCommand::SetSpatialAudio(enabled))
            .is_ok()
    }

    fn refresh(&self) -> bool {
        self.tx.send(ExternalCommand::Refresh).is_ok()
    }
}

/// Handle to the running background D-Bus service.
#[derive(Clone)]
pub struct DbusHandle {
    snapshot: Arc<Mutex<SharedSnapshot>>,
    notify_tx: mpsc::Sender<String>,
}

impl DbusHandle {
    pub fn update(&self, state: &HeadsetState, matched_preset: Option<&str>, presets: Vec<String>) {
        let next = SharedSnapshot::from_state(state, matched_preset, presets);
        let payload = next.status_json.clone();
        let changed = {
            let mut guard = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
            let changed = guard.status_json != payload;
            *guard = next;
            changed
        };
        if changed {
            let _ = self.notify_tx.send(payload);
        }
    }
}

/// Starts the `org.sennheiser.Control` session D-Bus service on a dedicated background thread.
/// Returns `None` if no session bus is available or if another instance already owns the name.
pub fn spawn_service(
    initial: SharedSnapshot,
    tx: mpsc::Sender<ExternalCommand>,
) -> Option<DbusHandle> {
    let snapshot = Arc::new(Mutex::new(initial));
    let service_snapshot = Arc::clone(&snapshot);
    let (notify_tx, notify_rx) = mpsc::channel::<String>();

    let (ready_tx, ready_rx) = mpsc::channel::<bool>();

    thread::Builder::new()
        .name("sennheiser-dbus".into())
        .spawn(move || {
            let service = ControlService {
                snapshot: service_snapshot,
                tx,
            };
            let conn = match Builder::session()
                .and_then(|b| b.name(DBUS_BUS_NAME))
                .and_then(|b| b.serve_at(DBUS_OBJECT_PATH, service))
                .and_then(Builder::build)
            {
                Ok(c) => c,
                Err(err) => {
                    tracing::warn!("D-Bus service unavailable: {err}");
                    let _ = ready_tx.send(false);
                    return;
                }
            };
            let _ = ready_tx.send(true);
            // Emit StatusChanged signals whenever the GUI pushes a new snapshot.
            while let Ok(status_json) = notify_rx.recv() {
                let _ = conn.emit_signal(
                    None::<&str>,
                    DBUS_OBJECT_PATH,
                    DBUS_INTERFACE,
                    "StatusChanged",
                    &(status_json,),
                );
            }
        })
        .ok()?;

    match ready_rx.recv() {
        Ok(true) => Some(DbusHandle {
            snapshot,
            notify_tx,
        }),
        _ => None,
    }
}

// --- Client helpers for CLI / scripts to reuse the running GUI instance ---

fn call_method<T, B>(method: &str, body: &B) -> Option<T>
where
    T: serde::de::DeserializeOwned + zbus::zvariant::Type,
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let conn = Connection::session().ok()?;
    let reply = conn
        .call_method(
            Some(DBUS_BUS_NAME),
            DBUS_OBJECT_PATH,
            Some(DBUS_INTERFACE),
            method,
            body,
        )
        .ok()?;
    reply.body().deserialize::<T>().ok()
}

pub fn client_get_status() -> Option<String> {
    call_method::<String, ()>("GetStatus", &())
}

pub fn client_set_noise_mode(mode: NoiseMode) -> Option<bool> {
    let name = match mode {
        NoiseMode::AdaptiveAnc => "adaptive",
        NoiseMode::CustomAnc => "custom",
        NoiseMode::Transparency => "transparency",
        NoiseMode::Off => "off",
    };
    call_method::<bool, _>("SetNoiseMode", &(name,))
}

pub fn client_cycle_noise_mode() -> Option<bool> {
    call_method::<bool, ()>("CycleNoiseMode", &())
}

pub fn client_set_eq_preset(name: &str) -> Option<bool> {
    call_method::<bool, _>("SetEqPreset", &(name,))
}

pub fn client_set_bass_boost(enabled: bool) -> Option<bool> {
    call_method::<bool, _>("SetBassBoost", &(enabled,))
}

pub fn client_set_spatial_audio(enabled: bool) -> Option<bool> {
    call_method::<bool, _>("SetSpatialAudio", &(enabled,))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_noise_mode_aliases() {
        assert_eq!(parse_noise_mode_str("adaptive"), Some(NoiseMode::AdaptiveAnc));
        assert_eq!(parse_noise_mode_str("ANC"), Some(NoiseMode::CustomAnc));
        assert_eq!(
            parse_noise_mode_str("transparency"),
            Some(NoiseMode::Transparency)
        );
        assert_eq!(parse_noise_mode_str("off"), Some(NoiseMode::Off));
        assert_eq!(parse_noise_mode_str("invalid"), None);
    }

    #[test]
    fn resolves_known_preset_names_case_insensitively() {
        let known = vec!["Neutral".to_string(), "Late Night".to_string()];
        assert_eq!(resolve_preset_name(&known, "neutral"), Some("Neutral"));
        assert_eq!(
            resolve_preset_name(&known, "  late night "),
            Some("Late Night")
        );
        assert_eq!(resolve_preset_name(&known, ""), None);
        assert_eq!(resolve_preset_name(&known, "Unknown"), None);
    }
}
