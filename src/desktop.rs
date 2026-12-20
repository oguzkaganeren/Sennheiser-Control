use std::collections::HashMap;
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use zbus::blocking::Connection;
use zbus::zvariant::Value;

use crate::dbus::ExternalCommand;
use crate::device::HeadsetState;
use crate::protocol::commands::BluetoothCodec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyUrgency {
    Low,
    Normal,
    Critical,
}

impl NotifyUrgency {
    fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::Critical => "critical",
        }
    }

    fn as_u8(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Normal => 1,
            Self::Critical => 2,
        }
    }
}

fn send_notification_dbus(title: &str, body: &str, urgency: NotifyUrgency) -> bool {
    let Ok(conn) = Connection::session() else {
        return false;
    };
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    hints.insert("urgency", Value::U8(urgency.as_u8()));
    let actions: Vec<&str> = Vec::new();
    conn.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "Sennheiser Control",
            0u32,
            "sennheiser-control",
            title,
            body,
            actions,
            hints,
            -1i32,
        ),
    )
    .is_ok()
}

/// Sends a best-effort Linux desktop notification via `org.freedesktop.Notifications` (D-Bus),
/// falling back to `notify-send` if the session notification service is unavailable.
pub fn send_notification(title: &str, body: &str, urgency: NotifyUrgency) {
    if send_notification_dbus(title, body, urgency) {
        return;
    }
    let _ = Command::new("notify-send")
        .arg("--app-name=Sennheiser Control")
        .arg("--urgency")
        .arg(urgency.as_str())
        .arg(title)
        .arg(body)
        .spawn();
}

/// Shows an actionable desktop notification asking whether to switch the default audio output
/// to the newly connected Sennheiser headset. If the user clicks the action button, sends
/// `ExternalCommand::SetDefaultOutput` over `tx`.
pub fn send_switch_output_notification(
    title: String,
    body: String,
    switch_label: String,
    open_label: String,
    sink_id: u32,
    sink_name: String,
    tx: mpsc::Sender<ExternalCommand>,
) {
    let _ = thread::Builder::new()
        .name("sennheiser-output-notify".into())
        .spawn(move || {
            let output = Command::new("notify-send")
                .arg("--app-name=Sennheiser Control")
                .arg("--icon=audio-headphones")
                .arg("--hint=string:desktop-entry:sennheiser-control")
                .arg("--urgency=normal")
                .arg("--expire-time=20000")
                .arg("--wait")
                .arg(format!("--action=switch={switch_label}"))
                .arg(format!("--action=open={open_label}"))
                .arg(&title)
                .arg(&body)
                .output();

            match output {
                Ok(out) if out.status.success() => {
                    if let Ok(action) = std::str::from_utf8(&out.stdout) {
                        match action.trim() {
                            "switch" => {
                                let _ = tx.send(ExternalCommand::SetDefaultOutput {
                                    sink_id,
                                    sink_name,
                                });
                            }
                            "open" => {
                                let _ = tx.send(ExternalCommand::ShowWindow);
                            }
                            _ => {}
                        }
                    }
                }
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    tracing::warn!(
                        "Output switch notification exited with {}: {}",
                        out.status,
                        stderr.trim()
                    );
                }
                Err(err) => {
                    tracing::warn!("Failed to spawn notify-send for output switch: {err}");
                }
            }
        });
}

/// Tracks meaningful headset state transitions so notifications fire only once per event.
#[derive(Debug, Default)]
pub struct DesktopNotifier {
    enabled: bool,
    was_connected: Option<bool>,
    last_codec: Option<BluetoothCodec>,
    notified_low_20: bool,
    notified_low_10: bool,
    notified_protect_80: bool,
    notified_full: bool,
}

impl DesktopNotifier {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Evaluates a new state snapshot and returns any notification events to emit.
    pub fn evaluate(&mut self, state: &HeadsetState) -> Vec<(String, String, NotifyUrgency)> {
        let mut events = Vec::new();
        if state.simulated {
            return events;
        }

        let name = state.model.display_name();

        if let Some(prev_connected) = self.was_connected
            && prev_connected != state.connected
        {
            if state.connected {
                let body = match state.battery {
                    Some(level) => format!("Connected ({level}% battery)."),
                    None => "Connected.".to_string(),
                };
                events.push((
                    format!("{name} — Connected"),
                    body,
                    NotifyUrgency::Low,
                ));
            } else {
                events.push((
                    format!("{name} — Disconnected"),
                    "Headset disconnected.".to_string(),
                    NotifyUrgency::Low,
                ));
            }
        }
        self.was_connected = Some(state.connected);

        if !state.connected {
            return events;
        }

        if let Some(level) = state.battery {
            if level > 25 {
                self.notified_low_20 = false;
                self.notified_low_10 = false;
            }
            if level < 78 {
                self.notified_protect_80 = false;
            }
            if level < 98 {
                self.notified_full = false;
            }

            if !state.charging && level <= 10 && !self.notified_low_10 {
                self.notified_low_10 = true;
                self.notified_low_20 = true;
                events.push((
                    format!("{name} — Critical Battery"),
                    format!("Battery is at {level}%. Please charge soon."),
                    NotifyUrgency::Critical,
                ));
            } else if !state.charging && level <= 20 && !self.notified_low_20 {
                self.notified_low_20 = true;
                events.push((
                    format!("{name} — Low Battery"),
                    format!("Battery is at {level}%."),
                    NotifyUrgency::Normal,
                ));
            } else if state.charging && level >= 100 && !self.notified_full {
                self.notified_full = true;
                events.push((
                    format!("{name} — Fully Charged"),
                    "Battery reached 100%.".to_string(),
                    NotifyUrgency::Low,
                ));
            } else if state.battery_protection
                && state.charging
                && level >= 80
                && !self.notified_protect_80
            {
                self.notified_protect_80 = true;
                events.push((
                    format!("{name} — Battery Protection"),
                    format!("Battery reached {level}% (protection limit)."),
                    NotifyUrgency::Low,
                ));
            }
        }

        if let Some(prev) = self.last_codec
            && prev != state.codec
            && state.codec != BluetoothCodec::None
        {
            events.push((
                format!("{name} — Codec Changed"),
                format!("{} → {}", prev.label(), state.codec.label()),
                NotifyUrgency::Low,
            ));
        }
        self.last_codec = Some(state.codec);

        events
    }

    /// Evaluates state and dispatches desktop notifications when enabled.
    pub fn process(&mut self, state: &HeadsetState) {
        let events = self.evaluate(state);
        if !self.enabled {
            return;
        }
        for (title, body, urgency) in events {
            send_notification(&title, &body, urgency);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state(battery: u8, charging: bool, codec: BluetoothCodec) -> HeadsetState {
        let mut s = HeadsetState::disconnected();
        s.connected = true;
        s.simulated = false;
        s.battery = Some(battery);
        s.charging = charging;
        s.codec = codec;
        s
    }

    #[test]
    fn emits_low_battery_and_codec_change_once() {
        let mut notifier = DesktopNotifier::new(false);

        let e1 = notifier.evaluate(&sample_state(80, false, BluetoothCodec::Aac));
        assert!(e1.is_empty());

        let e2 = notifier.evaluate(&sample_state(19, false, BluetoothCodec::Aac));
        assert_eq!(e2.len(), 1);
        assert!(e2[0].0.contains("Low Battery"));

        // Same low level does not re-notify
        let e3 = notifier.evaluate(&sample_state(18, false, BluetoothCodec::Aac));
        assert!(e3.is_empty());

        // Codec transition notifies
        let e4 = notifier.evaluate(&sample_state(18, false, BluetoothCodec::AptXAdaptive));
        assert_eq!(e4.len(), 1);
        assert!(e4[0].0.contains("Codec Changed"));

        // Critical level notifies
        let e5 = notifier.evaluate(&sample_state(9, false, BluetoothCodec::AptXAdaptive));
        assert_eq!(e5.len(), 1);
        assert_eq!(e5[0].2, NotifyUrgency::Critical);
    }

    #[test]
    fn ignores_simulated_headsets() {
        let mut notifier = DesktopNotifier::new(false);
        let mut s = sample_state(5, false, BluetoothCodec::Sbc);
        s.simulated = true;
        assert!(notifier.evaluate(&s).is_empty());
    }

    #[test]
    fn emits_connect_disconnect_and_battery_protection() {
        let mut notifier = DesktopNotifier::new(false);
        let mut disc = sample_state(80, false, BluetoothCodec::None);
        disc.connected = false;
        assert!(notifier.evaluate(&disc).is_empty());

        let mut conn = sample_state(80, true, BluetoothCodec::AptXAdaptive);
        conn.battery_protection = true;
        let events = notifier.evaluate(&conn);
        assert!(events.iter().any(|(t, _, _)| t.contains("Connected")));
        assert!(
            events
                .iter()
                .any(|(t, _, _)| t.contains("Battery Protection"))
        );

        let disc_events = notifier.evaluate(&disc);
        assert_eq!(disc_events.len(), 1);
        assert!(disc_events[0].0.contains("Disconnected"));
    }
}
